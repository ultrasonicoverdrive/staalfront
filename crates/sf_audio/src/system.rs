//! [`AudioSystem`]: the public face of the crate.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use kira::sound::static_sound::StaticSoundData;

use kira::{AudioManagerSettings, DefaultBackend};

use crate::bank::{Bank, Category, SoundDef};
use crate::live::{Live, Outcome, Play, Player};
use crate::music::{FallbackTracks, Mood, MusicConfig, Shuffle};
use crate::ra::{self, Catalog, EntryInfo, Mapping, MusicTracks, RaAudioConfig};
use crate::spatial::{self, Listener, SpatialParams};

/// Bank file relative to the asset root.
pub const BANK_FILE: &str = "audio/bank.ron";
/// Default music crossfade.
pub const DEFAULT_CROSSFADE: Duration = Duration::from_millis(1500);

/// Counters of what happened to play requests (for tests and a debug overlay).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Handed to the output (always 0 on the silent backend).
    pub played: u64,
    /// Dropped by voice limiting.
    pub limited: u64,
    /// Dropped because too quiet to matter (far from the listener).
    pub inaudible: u64,
    /// Name not in the bank.
    pub unknown: u64,
    /// File missing/undecodable or the output refused it.
    pub failed: u64,
}

pub struct AudioSystem {
    root: PathBuf,
    bank: Bank,
    /// `None` = silent backend: every call is accepted and does nothing.
    player: Option<Box<dyn Player>>,
    listener: Listener,
    params: SpatialParams,
    /// The master limiter numbers as last set (WP11.3c).
    limiter: crate::config::LimiterConfig,
    crossfade: Duration,
    category_volume: [f32; 4],
    master_volume: f32,
    rng: u32,
    /// The variant each sound with variants played last (WP11.2b), so the next play picks another.
    last_variant: BTreeMap<String, usize>,
    stats: Stats,
    warned: BTreeSet<String>,
    ra: Ra,
    music: MusicState,
    /// `Some` = recording what would be played (tests, debug); see [`AudioSystem::set_trace`].
    trace: Option<Vec<PlayTrace>>,
}

/// The mood-driven music (WP11.4).
struct MusicState {
    /// The mood the game asked for last.
    want: Option<Mood>,
    /// What was started for which mood (`None` track = silence / default).
    current: Option<(Mood, Option<String>)>,
    /// A Red Alert track plays (so a volume change reaches it).
    ra_track: bool,
    /// Auto-advance to another track when the running track finishes.
    auto_advance: bool,
    fallback: FallbackTracks,
    shuffle: [Shuffle; 2],
    fallback_shuffle: [Shuffle; 2],
    /// A track being decoded on a background thread.
    pending: Option<Pending>,
    /// Consecutive tracks that failed to decode, per mood.
    failures: [usize; 2],
    fallback_failures: [usize; 2],
    /// Alternates, so only the running track and its fading predecessor are in memory.
    slot: u8,
    /// Warned about this track already.
    warned: BTreeSet<String>,
    /// Record the tracks started (see [`AudioSystem::take_music_trace`]).
    trace_on: bool,
    trace: Vec<MusicTrace>,
    last_load: Option<MusicLoad>,
}

enum PendingKind {
    Ra,
    Fallback { looped: bool, volume: f32 },
}

struct TrackSpec {
    ra_track: bool,
    auto_advance: bool,
    looped: bool,
    gain: f32,
}

struct Pending {
    mood: Mood,
    name: String,
    kind: PendingKind,
    rx: Receiver<Result<(StaticSoundData, Duration), String>>,
}

/// A track the mood logic started (recorded when tracing).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MusicTrace {
    pub mood: Mood,
    /// Track label (entry name or `#id`), or the bank name of the default music.
    pub track: String,
}

/// What the last Red Alert track cost to load; decoding runs on a background thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MusicLoad {
    pub decode: Duration,
    /// Frames (stereo f32 in memory: 8 bytes each).
    pub frames: usize,
}

impl MusicState {
    fn new() -> Self {
        Self {
            want: None,
            current: None,
            ra_track: false,
            auto_advance: false,
            fallback: FallbackTracks::default(),
            shuffle: [Shuffle::new(0x2545_F491), Shuffle::new(0x9E37_79B1)],
            fallback_shuffle: [Shuffle::new(0x517C_C1B7), Shuffle::new(0x2722_0A95)],
            pending: None,
            failures: [0; 2],
            fallback_failures: [0; 2],
            slot: 0,
            warned: BTreeSet::new(),
            trace_on: false,
            trace: Vec::new(),
            last_load: None,
        }
    }
}

/// One accepted play request as the output would get it.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayTrace {
    pub name: String,
    /// The file played: as written in the bank (the picked variant), or `ra-audio:<event>` for a mapped
    /// Red Alert sound.
    pub file: String,
    /// Base volume x category volume x spatial gain.
    pub gain: f32,
    pub pan: f32,
}

/// Original Red Alert audio (WP11.7): off, loading on a background thread,
/// or ready with the events it replaces.
enum Ra {
    Off,
    Loading(Receiver<ra::Loaded>),
    Ready {
        catalog: Arc<Catalog>,
        events: BTreeSet<String>,
        music: MusicTracks,
    },
}

/// State of the original Red Alert audio, for the sound browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RaStatus {
    Off,
    Loading,
    /// Scanned: how many events now use a Red Alert sound.
    Ready {
        mapped: usize,
    },
}

/// Synthetic cache key of a decoded Red Alert sound.
fn ra_key(what: &str) -> PathBuf {
    PathBuf::from(format!("ra-audio:{what}"))
}

/// Bank entry used for a mapped event that has no CC0 sound yet.
fn default_def(key: &Path) -> SoundDef {
    SoundDef {
        file: key.display().to_string(),
        volume: 1.0,
        pitch_variation: 0.0,
        max_instances: crate::bank::DEFAULT_MAX_INSTANCES,
        category: Category::Sfx,
        looped: false,
        original_as_is: false,
        variants: Vec::new(),
    }
}

/// Which of `count` variants to play, from a random `roll`: any of them, except the one played `last` (when
/// there is more than one). Presentation only, so the randomness is fine (WP11.2b).
pub fn pick_variant(count: usize, last: Option<usize>, roll: u32) -> usize {
    match last {
        _ if count <= 1 => 0,
        Some(last) if last < count => {
            let i = roll as usize % (count - 1);
            if i >= last { i + 1 } else { i }
        }
        _ => roll as usize % count,
    }
}

/// A seed that differs per launch: the clock mixed with the OS-seeded
/// `RandomState` hasher. Presentation only (music shuffle), never in sf_sim.
fn launch_seed() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    if let Ok(t) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        h.write_u128(t.as_nanos());
    }
    h.finish()
}

impl AudioSystem {
    /// Open the default output device and load `<asset_root>/audio/bank.ron`.
    /// Without a usable device (no sound card, CI, a headless container) this
    /// returns a silent system instead of failing. Never panics.
    pub fn new(asset_root: impl Into<PathBuf>) -> Self {
        let mut sys = Self::silent(asset_root);
        // cpal can panic on exotic hosts; a missing device must never take the game down.
        let opened = std::panic::catch_unwind(|| {
            Live::<DefaultBackend>::new(AudioManagerSettings::default()).map_err(|e| e.to_string())
        });
        match opened {
            Ok(Ok(live)) => sys.player = Some(Box::new(live)),
            Ok(Err(e)) => eprintln!("sf_audio: no audio output ({e}); running silently"),
            Err(_) => eprintln!("sf_audio: audio backend panicked; running silently"),
        }
        // A fresh shuffle order per launch (presentation only; sf_sim never sees it).
        sys.reseed_music(launch_seed());
        sys
    }

    /// Reseed the per-mood shuffles. [`silent`](Self::silent) and the test
    /// constructors keep fixed seeds, so their order is reproducible.
    pub fn reseed_music(&mut self, seed: u64) {
        let lo = seed as u32;
        let hi = (seed >> 32) as u32;
        self.music.shuffle = [
            Shuffle::new(lo ^ 0x2545_F491),
            Shuffle::new(hi ^ 0x9E37_79B1),
        ];
        self.music.fallback_shuffle = [
            Shuffle::new(lo ^ 0x517C_C1B7),
            Shuffle::new(hi ^ 0x2722_0A95),
        ];
    }

    /// A system without output: accepts the whole API and does nothing
    /// (the bank is still loaded and validated).
    pub fn silent(asset_root: impl Into<PathBuf>) -> Self {
        let mut sys = Self {
            root: asset_root.into(),
            bank: Bank::default(),
            player: None,
            listener: Listener::default(),
            params: SpatialParams::default(),
            limiter: crate::config::LimiterConfig::default(),
            crossfade: DEFAULT_CROSSFADE,
            category_volume: [1.0; 4],
            master_volume: 1.0,
            rng: 0x9E37_79B9,
            last_variant: BTreeMap::new(),
            stats: Stats::default(),
            warned: BTreeSet::new(),
            ra: Ra::Off,
            music: MusicState::new(),
            trace: None,
        };
        sys.load_bank();
        sys
    }

    #[cfg(test)]
    pub(crate) fn with_player(root: impl Into<PathBuf>, player: Box<dyn Player>) -> Self {
        let mut sys = Self::silent(root);
        sys.player = Some(player);
        sys
    }

    /// True when there is no output device (all calls are no-ops).
    pub fn is_silent(&self) -> bool {
        self.player.is_none()
    }

    pub fn bank(&self) -> &Bank {
        &self.bank
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    // ---- bank -------------------------------------------------------------

    /// Re-read the bank file. On a parse error the old bank stays. Returns
    /// the validation warnings (also logged).
    pub fn reload_bank(&mut self) -> Vec<String> {
        if let Some(p) = &mut self.player {
            p.clear_cache();
        }
        self.load_bank()
    }

    /// Hook for `sf_engine`'s `on_asset_changed`: reloads when the bank file
    /// itself changed. Returns whether it did.
    pub fn on_asset_changed(&mut self, path: &Path) -> bool {
        if path.ends_with(BANK_FILE) {
            self.reload_bank();
            true
        } else {
            false
        }
    }

    fn load_bank(&mut self) -> Vec<String> {
        let path = self.root.join(BANK_FILE);
        let mut bank = match Bank::load(&path) {
            Ok(b) => b,
            Err(e) => {
                let msg = format!("{} ({}); keeping the previous bank", e, path.display());
                eprintln!("sf_audio: {msg}");
                return vec![msg];
            }
        };
        let root = self.root.clone();
        let warnings = bank.validate(|f| root.join(f).is_file());
        for w in &warnings {
            eprintln!("sf_audio: {w}");
        }
        self.bank = bank;
        self.warned.clear();
        warnings
    }

    // ---- settings ---------------------------------------------------------

    /// Set the listener from the camera; call once per frame.
    pub fn set_listener(&mut self, listener: Listener) {
        self.listener = listener;
    }

    /// The listener as last set.
    pub fn listener(&self) -> Listener {
        self.listener
    }

    /// The numbers of the master limiter on the main track (`audio.ron` `limiter`, WP11.3c). Without an output
    /// device there is nothing to set.
    pub fn set_limiter(&mut self, limiter: crate::config::LimiterConfig) {
        self.limiter = limiter;
        if let Some(p) = self.player.as_mut() {
            p.set_limiter(limiter.ceiling, limiter.release_ms);
        }
    }

    /// The master limiter numbers as last set (the shipped ones until [`set_limiter`](Self::set_limiter)).
    pub fn limiter(&self) -> crate::config::LimiterConfig {
        self.limiter
    }

    pub fn set_spatial_params(&mut self, params: SpatialParams) {
        self.params = params;
    }

    /// The spatial numbers as last set: the one copy the output and the
    /// fight-sound planner both use.
    pub fn spatial_params(&self) -> SpatialParams {
        self.params
    }

    /// Default crossfade/fade-out time for [`play_music`](Self::play_music)
    /// and [`stop_music`](Self::stop_music).
    pub fn set_crossfade(&mut self, d: Duration) {
        self.crossfade = d;
    }

    pub fn crossfade(&self) -> Duration {
        self.crossfade
    }

    /// Linear volume of a category (`1.0` default), applied to new sounds
    /// and, for music, to the running track.
    pub fn set_category_volume(&mut self, category: Category, volume: f32) {
        let v = if volume.is_finite() {
            volume.max(0.0)
        } else {
            1.0
        };
        self.category_volume[category.index()] = v;
        self.refresh_music_gain(Some(category));
    }

    /// The volume of a category on its own, without the master volume.
    pub fn category_volume(&self, category: Category) -> f32 {
        self.category_volume[category.index()]
    }

    /// The master volume (`1.0` default, WP11.5b): multiplies every category, the interface sounds
    /// included. Applied to new sounds and to the running music track.
    pub fn set_master_volume(&mut self, volume: f32) {
        self.master_volume = if volume.is_finite() {
            volume.max(0.0)
        } else {
            1.0
        };
        self.refresh_music_gain(None);
    }

    pub fn master_volume(&self) -> f32 {
        self.master_volume
    }

    /// What a sound of `category` is multiplied by: its own volume times the master volume.
    pub fn effective_volume(&self, category: Category) -> f32 {
        self.category_volume[category.index()] * self.master_volume
    }

    /// The running music track follows a volume change: a Red Alert track at once with the music
    /// volume; a bank track by its own category (`only`), or whichever it is when the master changed.
    fn refresh_music_gain(&mut self, only: Option<Category>) {
        let ra_gain = self.effective_volume(Category::Music);
        let ra_wanted = only.is_none_or(|c| c == Category::Music);
        if ra_wanted
            && self.music.ra_track
            && let Some(p) = &mut self.player
        {
            p.set_music_gain(ra_gain);
        } else if let Some(p) = &mut self.player
            && let Some(def) = p.music_name().and_then(|n| self.bank.get(n))
            && only.is_none_or(|c| def.category == c)
        {
            p.set_music_gain(
                def.volume * self.category_volume[def.category.index()] * self.master_volume,
            );
        }
    }

    // ---- playing ----------------------------------------------------------

    /// Play a sound without position (UI, announcements).
    pub fn play(&mut self, name: &str) {
        self.play_with(name, None, None, 1.0);
    }

    /// Play a sound without position in `category`, whatever the sound's own entry says: how the unit
    /// voices get the voice volume (WP11.5b) and the settings screen's test sounds the volume of their
    /// slider.
    pub fn play_as(&mut self, name: &str, category: Category) {
        self.play_with(name, None, Some(category), 1.0);
    }

    /// Play a sound at a world position (`+Y` up), relative to the listener.
    pub fn play_at(&mut self, name: &str, world_pos: [f32; 3]) {
        self.play_with(name, Some(world_pos), None, 1.0);
    }

    /// [`play_at`](Self::play_at) with the gain multiplied by `scale` (the frame limiter of `FxSound`).
    pub fn play_at_scaled(&mut self, name: &str, world_pos: [f32; 3], scale: f32) {
        self.play_with(name, Some(world_pos), None, scale);
    }

    /// The gain [`play_at`](Self::play_at) would give `name` at `world_pos` (volume, category, master
    /// and distance); 0 when it would not play. Starts nothing.
    pub fn gain_at(&mut self, name: &str, world_pos: [f32; 3]) -> f32 {
        let Some((def, _)) = self.resolve(name) else {
            return 0.0;
        };
        let m = spatial::mix(&self.listener, world_pos, &self.params);
        if m.is_audible(&self.params) {
            self.base_gain(&def, None) * m.gain
        } else {
            0.0
        }
    }

    /// Whether `name` has a sound to play: in the bank, or replaced by a
    /// mapped Red Alert sound. Unlike [`play`](Self::play) it never warns.
    pub fn has_sound(&self, name: &str) -> bool {
        self.bank.get(name).is_some()
            || matches!(&self.ra, Ra::Ready { events, .. } if events.contains(name))
    }

    /// Whether `name` plays as a mapped original (Red Alert) sound instead of the bank's own file.
    pub fn is_original(&self, name: &str) -> bool {
        matches!(&self.ra, Ra::Ready { events, .. } if events.contains(name))
    }

    /// Whether a voice of any of the sounds `names` is still sounding. Always `false` without an output
    /// device. The unit voices use it to speak one at a time (WP11.2).
    pub fn is_playing(&self, names: &[&str]) -> bool {
        self.player
            .as_ref()
            .is_some_and(|p| names.iter().any(|n| p.playing(n)))
    }

    /// Start (`true`) or stop (`false`) recording the play requests that get
    /// past the lookup and the audibility check, with the gain and pan the
    /// output would get. Works without a device; for tests and a debug view.
    pub fn set_trace(&mut self, on: bool) {
        self.trace = on.then(Vec::new);
    }

    /// The recorded requests since the last call (empty when not tracing).
    pub fn take_trace(&mut self) -> Vec<PlayTrace> {
        self.trace.as_mut().map(std::mem::take).unwrap_or_default()
    }

    fn play_with(
        &mut self,
        name: &str,
        pos: Option<[f32; 3]>,
        category: Option<Category>,
        scale: f32,
    ) {
        // Look the name up first so unknown names warn even without a device.
        let Some((def, mut path)) = self.resolve(name) else {
            return;
        };
        // A play turned down to nothing starts nothing: it would be silent and still take a voice slot (`max_instances`).
        if scale <= 0.0 {
            return;
        }
        if self.player.is_none() && self.trace.is_none() {
            return;
        }
        let (mut gain, mut pan) = (self.base_gain(&def, category) * scale, 0.0);
        if let Some(pos) = pos {
            let m = spatial::mix(&self.listener, pos, &self.params);
            if !m.is_audible(&self.params) {
                self.stats.inaudible += 1;
                return;
            }
            gain *= m.gain;
            pan = m.pan;
        }
        // The variant is picked only for a play that gets this far; it counts as the last one only once the
        // output took it (below), so a dropped play never moves it. A mapped original is never a bank file:
        // with `original_as_is: false` its definition is the bank's, variants included, and the key stays.
        let original = self.is_original(name);
        let mut pick = None;
        let file = if original {
            path.display().to_string()
        } else if def.variants.is_empty() {
            def.file.clone()
        } else {
            let (i, f) = self.pick_file(name, &def);
            pick = Some(i);
            path = self.root.join(&f);
            f
        };
        if let Some(t) = &mut self.trace {
            t.push(PlayTrace {
                name: name.to_string(),
                file,
                gain,
                pan,
            });
        }
        let rate = self.rate_for(&def);
        let outcome = self.player.as_mut().map(|p| {
            p.play(&Play {
                name,
                path: &path,
                gain,
                pan,
                rate,
                max_instances: def.max_instances,
                looped: def.looped,
            })
        });
        let taken = match outcome {
            Some(o) => matches!(o, Outcome::Played | Outcome::AlreadyPlaying),
            None => true, // tracing without a device: what would have been played
        };
        if let (Some(i), true) = (pick, taken) {
            self.last_variant.insert(name.to_string(), i);
        }
        self.record(outcome);
    }

    /// Start a music track, crossfading from the current one over
    /// [`crossfade`](Self::crossfade). Playing the running track again does nothing.
    pub fn play_music(&mut self, name: &str) {
        let Some((def, path)) = self.resolve(name) else {
            return;
        };
        if self.player.is_none() {
            return;
        }
        let gain = self.base_gain(&def, None);
        let fade = self.crossfade;
        let outcome = self.player.as_mut().map(|p| {
            p.play_music(
                &Play {
                    name,
                    path: &path,
                    gain,
                    pan: 0.0,
                    rate: 1.0,
                    max_instances: 1,
                    looped: def.looped,
                },
                fade,
            )
        });
        self.record(outcome);
    }

    /// Speaks the line in `file` (under the asset root) from `offset` on, at the voice volume (WP12.8-7).
    pub fn play_line(&mut self, file: &str, offset: Duration) {
        let path = self.root.join(file);
        let gain = self.effective_volume(Category::Voice);
        let outcome = self
            .player
            .as_mut()
            .map(|p| p.play_line(&path, gain, offset));
        self.record(outcome);
    }

    pub fn pause_line(&mut self) {
        if let Some(p) = &mut self.player {
            p.pause_line();
        }
    }

    pub fn resume_line(&mut self) {
        if let Some(p) = &mut self.player {
            p.resume_line();
        }
    }

    pub fn stop_line(&mut self) {
        if let Some(p) = &mut self.player {
            p.stop_line();
        }
    }

    /// Fade the music out over [`crossfade`](Self::crossfade) and stop it.
    pub fn stop_music(&mut self) {
        let fade = self.crossfade;
        if let Some(p) = &mut self.player {
            p.stop_music(fade);
        }
    }

    /// Name of the running music track.
    pub fn current_music(&self) -> Option<&str> {
        self.player.as_ref().and_then(|p| p.music_name())
    }

    /// Per-frame housekeeping (releases finished voices, picks up the
    /// original Red Alert sounds once their background load is done).
    pub fn update(&mut self) {
        if let Some(p) = &mut self.player {
            p.tick();
        }
        self.poll_ra();
        self.drive_music();
    }

    // ---- dynamic music (WP11.4) -------------------------------------------

    /// The crossfade and the default tracks of `audio.ron` (`music`).
    pub fn set_music_config(&mut self, c: &MusicConfig) {
        self.crossfade = Duration::from_millis(u64::from(c.crossfade_ms));
        self.music.fallback = c.fallback.clone();
        self.music.fallback_failures = [0; 2];
    }

    /// The music should sound like `mood`. Cheap to call every frame: it only
    /// does something when the mood changed or the running track ended. The
    /// track is one of the player's own Red Alert tracks of the mood (shuffled)
    /// when "Use original Red Alert audio" is on, else one of the mood's
    /// configured fallback tracks (shuffled), else there is silence.
    pub fn set_music_mood(&mut self, mood: Mood) {
        self.music.want = Some(mood);
        self.drive_music();
    }

    /// Record (or stop recording) the tracks the mood logic starts, also on
    /// a silent system (where nothing is decoded).
    pub fn set_music_trace(&mut self, on: bool) {
        self.music.trace_on = on;
        if !on {
            self.music.trace.clear();
        }
    }

    /// The tracks the mood logic started since the last call (only recorded
    /// while [`set_music_trace`](Self::set_music_trace) is on).
    pub fn take_music_trace(&mut self) -> Vec<MusicTrace> {
        std::mem::take(&mut self.music.trace)
    }

    /// What the last Red Alert track needed to load.
    pub fn last_music_load(&self) -> Option<MusicLoad> {
        self.music.last_load
    }

    fn note_music(&mut self, mood: Mood, track: &str) {
        if self.music.trace_on {
            self.music.trace.push(MusicTrace {
                mood,
                track: track.to_string(),
            });
        }
    }

    fn drive_music(&mut self) {
        let Some(mood) = self.music.want else { return };
        // A track being decoded: start it when ready (unless the mood moved on).
        if let Some(pend) = self.music.pending.take() {
            match pend.rx.try_recv() {
                Err(TryRecvError::Empty) if pend.mood == mood => {
                    self.music.pending = Some(pend);
                    return;
                }
                Err(TryRecvError::Empty) | Ok(Ok(_)) if pend.mood != mood => {}
                Ok(Ok((data, took))) => {
                    match pend.kind {
                        PendingKind::Ra => {
                            self.music.failures[mood.index()] = 0;
                            self.music.last_load = Some(MusicLoad {
                                decode: took,
                                frames: data.frames.len(),
                            });
                            let gain = self.effective_volume(Category::Music);
                            self.start_decoded_track(
                                mood,
                                &pend.name,
                                data,
                                TrackSpec {
                                    ra_track: true,
                                    auto_advance: true,
                                    looped: false,
                                    gain,
                                },
                            );
                        }
                        PendingKind::Fallback { looped, volume } => {
                            self.music.fallback_failures[mood.index()] = 0;
                            let gain = self.bank.get(&pend.name).map_or_else(
                                || volume * self.effective_volume(Category::Music),
                                |def| self.base_gain(def, None),
                            );
                            self.start_decoded_track(
                                mood,
                                &pend.name,
                                data,
                                TrackSpec {
                                    ra_track: false,
                                    auto_advance: !looped,
                                    looped,
                                    gain,
                                },
                            );
                        }
                    }
                    return;
                }
                Ok(Err(e)) => match pend.kind {
                    PendingKind::Ra => {
                        if self.music.warned.insert(pend.name.clone()) {
                            eprintln!(
                                "sf_audio: cannot play Red Alert track '{}': {e}; skipping",
                                pend.name
                            );
                        }
                        self.music.failures[pend.mood.index()] += 1;
                    }
                    PendingKind::Fallback { .. } => {
                        if self.music.warned.insert(pend.name.clone()) {
                            eprintln!(
                                "sf_audio: cannot play music track '{}': {e}; skipping",
                                pend.name
                            );
                        }
                        self.music.fallback_failures[pend.mood.index()] += 1;
                        self.stats.failed += 1;
                    }
                },
                Err(TryRecvError::Disconnected) => match pend.kind {
                    PendingKind::Ra => self.music.failures[pend.mood.index()] += 1,
                    PendingKind::Fallback { .. } => {
                        self.music.fallback_failures[pend.mood.index()] += 1;
                    }
                },
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.player.is_none() && !self.music.trace_on {
            return;
        }
        let ended = self.music.auto_advance
            && self
                .player
                .as_ref()
                .is_some_and(|p| p.music_name().is_none());
        let up_to_date = matches!(&self.music.current, Some((m, _)) if *m == mood) && !ended;
        if up_to_date {
            return;
        }
        let tracks: Vec<EntryInfo> = match &self.ra {
            Ra::Ready { music, .. } => music.get(mood).to_vec(),
            _ => Vec::new(),
        };
        if !tracks.is_empty() && self.music.failures[mood.index()] < tracks.len() {
            let i = self.music.shuffle[mood.index()]
                .next(tracks.len())
                .unwrap_or(0);
            let entry = tracks[i].clone();
            let name = entry.label();
            if self.player.is_none() {
                // No output: record the choice, decode nothing.
                self.note_music(mood, &name);
                self.music.current = Some((mood, Some(name)));
                return;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("sf_audio music".into())
                .spawn(move || {
                    let t = Instant::now();
                    let r = ra::decode_entry(&entry).map(|p| (p.to_static_sound(), t.elapsed()));
                    let _ = tx.send(r);
                });
            match spawned {
                // The old track keeps playing until this one is decoded.
                Ok(_) => {
                    self.music.pending = Some(Pending {
                        mood,
                        name,
                        kind: PendingKind::Ra,
                        rx,
                    });
                    self.music.current = None;
                }
                Err(e) => {
                    eprintln!("sf_audio: cannot start the music loader ({e})");
                    self.music.failures[mood.index()] = usize::MAX / 2;
                }
            }
            return;
        }
        // No Red Alert track for this mood: shuffled fallback playlist, or silence.
        self.music.ra_track = false;
        let playlist: Vec<(&str, &SoundDef)> = self
            .music
            .fallback
            .list(mood)
            .iter()
            .filter_map(|n| self.bank.get(n).map(|d| (n.as_str(), d)))
            .collect();
        if !playlist.is_empty() && self.music.fallback_failures[mood.index()] < playlist.len() {
            let i = self.music.fallback_shuffle[mood.index()]
                .next(playlist.len())
                .unwrap_or(0);
            let (name_ref, def) = playlist[i];
            let name = name_ref.to_string();
            if self.player.is_none() {
                // No output: record the choice, decode nothing.
                self.note_music(mood, &name);
                self.music.current = Some((mood, Some(name)));
                return;
            }
            let looped = playlist.len() == 1 && def.looped;
            let volume = def.volume;
            let path = self.root.join(&def.file);
            let (tx, rx) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("sf_audio music".into())
                .spawn(move || {
                    let t = Instant::now();
                    let r = StaticSoundData::from_file(&path)
                        .map(|d| (d, t.elapsed()))
                        .map_err(|e| e.to_string());
                    let _ = tx.send(r);
                });
            match spawned {
                // The old track keeps playing until this one is decoded.
                Ok(_) => {
                    self.music.pending = Some(Pending {
                        mood,
                        name,
                        kind: PendingKind::Fallback { looped, volume },
                        rx,
                    });
                    self.music.current = None;
                }
                Err(e) => {
                    eprintln!("sf_audio: cannot start the music loader ({e})");
                    self.music.fallback_failures[mood.index()] = usize::MAX / 2;
                }
            }
            return;
        }
        // Silence: fade out whatever the previous mood left running.
        self.music.auto_advance = false;
        self.stop_music();
        self.music.current = Some((mood, None));
    }

    fn start_decoded_track(
        &mut self,
        mood: Mood,
        name: &str,
        data: StaticSoundData,
        spec: TrackSpec,
    ) {
        let key = ra_key(&format!("music.{}", self.music.slot));
        self.music.slot ^= 1;
        let fade = self.crossfade;
        let Some(p) = &mut self.player else { return };
        p.inject(key.clone(), data);
        let outcome = p.play_music(
            &Play {
                name,
                path: &key,
                gain: spec.gain,
                pan: 0.0,
                rate: 1.0,
                max_instances: 1,
                looped: spec.looped,
            },
            fade,
        );
        self.record(Some(outcome));
        self.note_music(mood, name);
        self.music.ra_track = spec.ra_track && outcome != Outcome::Failed;
        self.music.auto_advance = spec.auto_advance && outcome != Outcome::Failed;
        self.music.current = Some((mood, Some(name.to_string())));
    }

    // ---- original Red Alert audio (WP11.7) ---------------------------------

    /// "Use original Red Alert audio": scan `config.path` and decode the
    /// sounds named in `audio/ra_mapping.ron` on a background thread; they
    /// replace their events once [`update`](Self::update) sees the result.
    /// Disabled, an empty path, or nothing found: the CC0 sounds stay, with
    /// one warning on stderr. Never blocks and never panics.
    pub fn enable_original_audio(&mut self, config: &RaAudioConfig) {
        self.ra = Ra::Off;
        self.music.pending = None;
        self.music.current = None;
        self.music.ra_track = false;
        self.music.auto_advance = false;
        self.music.failures = [0; 2];
        self.music.fallback_failures = [0; 2];
        if !config.enabled {
            return;
        }
        if config.path.trim().is_empty() {
            eprintln!(
                "sf_audio: original Red Alert audio is on but no path is set; using the CC0 sounds"
            );
            return;
        }
        let mapping = Mapping::load(&self.root).unwrap_or_else(|e| {
            eprintln!("sf_audio: no Red Alert sound mapping ({e}); only the sound browser works");
            Mapping::default()
        });
        let path = PathBuf::from(config.path.trim());
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("sf_audio ra loader".into())
            .spawn(move || {
                let loaded = ra::load(&path, &mapping, &ra::crypto::RsaKey::westwood());
                let _ = tx.send(loaded);
            });
        match spawned {
            Ok(_) => self.ra = Ra::Loading(rx),
            Err(e) => eprintln!(
                "sf_audio: cannot start the Red Alert audio loader ({e}); using the CC0 sounds"
            ),
        }
    }

    pub fn original_audio_status(&self) -> RaStatus {
        match &self.ra {
            Ra::Off => RaStatus::Off,
            Ra::Loading(_) => RaStatus::Loading,
            Ra::Ready { events, .. } => RaStatus::Ready {
                mapped: events.len(),
            },
        }
    }

    /// What was found under the configured path (the sound browser).
    pub fn original_audio_catalog(&self) -> Option<Arc<Catalog>> {
        match &self.ra {
            Ra::Ready { catalog, .. } => Some(Arc::clone(catalog)),
            _ => None,
        }
    }

    /// Sound browser: decode one entry and play it (UI category, no
    /// position). Returns the decode error to show next to the entry.
    pub fn play_original_entry(&mut self, entry: &EntryInfo) -> Result<(), String> {
        let pcm = ra::decode_entry(entry)?;
        let ui_gain = self.effective_volume(Category::Ui);
        let Some(p) = &mut self.player else {
            return Ok(());
        };
        // One key: only the last-played browser sound stays in memory.
        let key = ra_key("browser");
        p.inject(key.clone(), pcm.to_static_sound());
        let outcome = p.play(&Play {
            name: "ra.browser",
            path: &key,
            gain: ui_gain,
            pan: 0.0,
            rate: 1.0,
            max_instances: 4,
            looped: false,
        });
        self.record(Some(outcome));
        match outcome {
            Outcome::Failed => Err("the output refused the sound".into()),
            _ => Ok(()),
        }
    }

    fn poll_ra(&mut self) {
        let Ra::Loading(rx) = &self.ra else { return };
        let loaded = match rx.try_recv() {
            Ok(l) => l,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                eprintln!("sf_audio: the Red Alert audio loader stopped; using the CC0 sounds");
                self.ra = Ra::Off;
                return;
            }
        };
        if let Some(w) = &loaded.warning {
            eprintln!("sf_audio: {w}");
        }
        let mut events = BTreeSet::new();
        for (event, data) in loaded.sounds {
            if let Some(p) = &mut self.player {
                p.inject(ra_key(&event), data);
            }
            events.insert(event);
        }
        self.ra = Ra::Ready {
            catalog: Arc::new(loaded.catalog),
            events,
            music: loaded.music,
        };
        // The Red Alert tracks are known now: pick again (also after a default was chosen).
        self.music.current = None;
        self.music.failures = [0; 2];
        self.music.fallback_failures = [0; 2];
    }

    // ---- helpers ----------------------------------------------------------

    /// The definition and file for a name: a mapped Red Alert sound first
    /// (with the bank's volume and category when the event has one, unless
    /// that entry is `original_as_is`), else the bank.
    fn resolve(&mut self, name: &str) -> Option<(SoundDef, PathBuf)> {
        if let Ra::Ready { events, .. } = &self.ra
            && events.contains(name)
        {
            let key = ra_key(name);
            // The bank's volume, pitch and cap are tuned for the CC0 file; an entry marked `original_as_is`
            // (the fight sounds) gives the original the plain playback it had before the bank had them.
            let def = match self.bank.get(name) {
                Some(d) if !d.original_as_is => d.clone(),
                _ => default_def(&key),
            };
            return Some((def, key));
        }
        let def = self.lookup(name)?;
        let path = self.root.join(&def.file);
        Some((def, path))
    }

    fn lookup(&mut self, name: &str) -> Option<SoundDef> {
        match self.bank.get(name) {
            Some(d) => Some(d.clone()),
            None => {
                self.stats.unknown += 1;
                if self.warned.insert(name.to_string()) {
                    eprintln!("sf_audio: unknown sound '{name}'; skipping");
                }
                None
            }
        }
    }

    /// The sound's own volume times its category's (`category` when the caller names one) and the master.
    fn base_gain(&self, def: &SoundDef, category: Option<Category>) -> f32 {
        def.volume * self.effective_volume(category.unwrap_or(def.category))
    }

    /// One of the sound's files for this play (`file` or a variant), never the one it played last.
    /// Its index among `file` and the variants, and the file (as written in the bank). Files that are not on
    /// disk are skipped (a missing variant warned when the bank loaded); with none on disk, `file` is played
    /// and fails like any missing sound.
    fn pick_file(&mut self, name: &str, def: &SoundDef) -> (usize, String) {
        let present: Vec<(usize, &str)> = def
            .files()
            .enumerate()
            .filter(|(_, f)| self.root.join(f).is_file())
            .collect();
        if present.is_empty() {
            return (0, def.file.clone());
        }
        let last = self
            .last_variant
            .get(name)
            .and_then(|l| present.iter().position(|(i, _)| i == l));
        let roll = self.next_random();
        let (i, f) = present[pick_variant(present.len(), last, roll)];
        (i, f.to_string())
    }

    fn next_random(&mut self) -> u32 {
        // xorshift32
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    /// Playback rate with the sound's random pitch variation applied.
    fn rate_for(&mut self, def: &SoundDef) -> f64 {
        if def.pitch_variation <= 0.0 {
            return 1.0;
        }
        // xorshift32 -> uniform in [-1, 1]
        let x = self.next_random();
        let unit = f64::from(x) / f64::from(u32::MAX) * 2.0 - 1.0;
        1.0 + unit * f64::from(def.pitch_variation)
    }

    fn record(&mut self, outcome: Option<Outcome>) {
        match outcome {
            Some(Outcome::Played) => self.stats.played += 1,
            Some(Outcome::Limited) => self.stats.limited += 1,
            Some(Outcome::Failed) => self.stats.failed += 1,
            Some(Outcome::AlreadyPlaying) | None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AudioConfig;
    use crate::ra::RaAudioConfig;
    use kira::backend::mock::{MockBackend, MockBackendSettings};

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    fn mock_system() -> AudioSystem {
        let settings = AudioManagerSettings::<MockBackend> {
            backend_settings: MockBackendSettings { sample_rate: 22050 },
            ..Default::default()
        };
        AudioSystem::with_player(assets(), Box::new(Live::new(settings).unwrap()))
    }

    /// A scratch asset root with a custom bank (and the click wav next to it).
    fn scratch(name: &str, bank: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sf_audio_{}_{name}", std::process::id()));
        std::fs::create_dir_all(d.join("audio/sfx")).unwrap();
        std::fs::copy(
            assets().join("audio/sfx/test_click.wav"),
            d.join("audio/sfx/test_click.wav"),
        )
        .unwrap();
        std::fs::write(d.join("audio/bank.ron"), bank).unwrap();
        d
    }

    #[test]
    fn has_sound_never_warns_and_the_trace_records_gain_and_pan() {
        let mut s = AudioSystem::silent(assets());
        assert!(s.has_sound("test_click"));
        assert!(!s.has_sound("building.placed"));
        assert_eq!(s.stats().unknown, 0, "asking is not playing");
        // Not tracing: nothing recorded.
        s.play_at("test_click", [1.0, 0.0, 1.0]);
        assert!(s.take_trace().is_empty());
        // Tracing works without a device and records what the output would get: base volume (0.8)
        // x the model's gain, and the model's pan.
        s.set_trace(true);
        let l = Listener::new([0.0; 3], [1.0, 0.0, 0.0], 120.0);
        s.set_listener(l);
        s.play_at("test_click", [30.0, 0.0, 0.0]);
        s.play_at("test_click", [900.0, 0.0, 0.0]); // inaudible: not recorded
        s.play_at("no_such_sound", [0.0; 3]); // unknown: not recorded
        let m = spatial::mix(&l, [30.0, 0.0, 0.0], &SpatialParams::default());
        assert_eq!(
            s.take_trace(),
            vec![PlayTrace {
                name: "test_click".into(),
                file: "audio/sfx/test_click.wav".into(),
                gain: 0.8 * m.gain,
                pan: m.pan,
            }]
        );
        assert!(s.take_trace().is_empty());
        s.set_trace(false);
        s.play_at("test_click", [30.0, 0.0, 0.0]);
        assert!(s.take_trace().is_empty());
    }

    #[test]
    fn loads_the_shipped_bank() {
        let sys = AudioSystem::silent(assets());
        assert!(sys.bank().get("test_click").is_some());
    }

    #[test]
    fn silent_system_accepts_the_whole_api() {
        let mut s = AudioSystem::silent(assets());
        assert!(s.is_silent());
        s.set_listener(Listener::default());
        s.set_spatial_params(SpatialParams::default());
        s.set_crossfade(Duration::from_secs(2));
        s.set_category_volume(Category::Music, 0.5);
        s.play("test_click");
        s.play_at("test_click", [1.0, 0.0, 2.0]);
        s.play("does_not_exist");
        s.play_music("test_click");
        s.play_music("test_click");
        s.play_music("does_not_exist");
        s.stop_music();
        s.update();
        assert!(s.reload_bank().is_empty());
        assert_eq!(s.current_music(), None);
        // Only the two unknown names are noticed (and warned about) without a device.
        assert_eq!(
            s.stats(),
            Stats {
                unknown: 2,
                ..Stats::default()
            }
        );
    }

    #[test]
    fn missing_bank_file_is_survivable() {
        let mut s = AudioSystem::silent("/no/such/assets");
        assert!(s.bank().sounds.is_empty());
        s.play("anything");
    }

    #[test]
    fn plays_with_the_mock_output_and_counts() {
        let mut s = mock_system();
        assert!(!s.is_silent());
        s.play("test_click");
        s.play_at("test_click", [0.0, 0.0, 0.0]);
        s.play("nope");
        // far away: dropped before a voice is used
        s.play_at("test_click", [1.0e6, 0.0, 0.0]);
        let st = s.stats();
        assert_eq!(st.played, 2);
        assert_eq!(st.unknown, 1);
        assert_eq!(st.inaudible, 1);
    }

    #[test]
    fn voice_limit_from_the_bank_applies() {
        let d = scratch(
            "limit",
            r#"(sounds: {"shot": (file: "audio/sfx/test_click.wav", max_instances: 2)})"#,
        );
        let settings = AudioManagerSettings::<MockBackend> {
            backend_settings: MockBackendSettings { sample_rate: 22050 },
            ..Default::default()
        };
        let mut s = AudioSystem::with_player(&d, Box::new(Live::new(settings).unwrap()));
        for _ in 0..100 {
            s.play("shot");
        }
        assert_eq!(s.stats().played, 2);
        assert_eq!(s.stats().limited, 98);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn missing_sound_file_is_a_failed_play_not_a_panic() {
        let d = scratch(
            "missing",
            r#"(sounds: {"ghost": (file: "audio/sfx/ghost.wav")})"#,
        );
        let settings = AudioManagerSettings::<MockBackend> {
            backend_settings: MockBackendSettings { sample_rate: 22050 },
            ..Default::default()
        };
        let mut s = AudioSystem::with_player(&d, Box::new(Live::new(settings).unwrap()));
        s.play("ghost");
        s.play_music("ghost");
        assert_eq!(s.stats().failed, 2);
        assert_eq!(s.current_music(), None);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn music_crossfade_through_the_system() {
        let mut s = mock_system();
        s.set_crossfade(Duration::from_millis(250));
        assert_eq!(s.crossfade(), Duration::from_millis(250));
        s.play_music("test_click");
        assert_eq!(s.current_music(), Some("test_click"));
        s.play_music("test_loop");
        assert_eq!(s.current_music(), Some("test_loop"));
        s.set_category_volume(Category::Music, 0.25);
        assert_eq!(s.category_volume(Category::Music), 0.25);
        s.stop_music();
        assert_eq!(s.current_music(), None);
    }

    #[test]
    fn reload_keeps_the_old_bank_on_a_parse_error() {
        let d = scratch(
            "reload",
            r#"(sounds: {"a": (file: "audio/sfx/test_click.wav")})"#,
        );
        let mut s = AudioSystem::silent(&d);
        assert!(s.bank().get("a").is_some());

        std::fs::write(d.join("audio/bank.ron"), "(sounds: {").unwrap();
        let w = s.reload_bank();
        assert_eq!(w.len(), 1);
        assert!(s.bank().get("a").is_some(), "old bank kept");

        std::fs::write(
            d.join("audio/bank.ron"),
            r#"(sounds: {"b": (file: "audio/sfx/test_click.wav")})"#,
        )
        .unwrap();
        assert!(s.on_asset_changed(&d.join("audio/bank.ron")));
        assert!(s.bank().get("a").is_none() && s.bank().get("b").is_some());
        assert!(!s.on_asset_changed(&d.join("config/input.ron")));
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn pitch_variation_stays_in_range_and_varies() {
        let mut s = AudioSystem::silent(assets());
        let def = SoundDef {
            file: "x.wav".into(),
            volume: 1.0,
            pitch_variation: 0.1,
            max_instances: 1,
            category: Category::Sfx,
            looped: false,
            original_as_is: false,
            variants: Vec::new(),
        };
        let rates: Vec<f64> = (0..200).map(|_| s.rate_for(&def)).collect();
        assert!(rates.iter().all(|r| (0.9..=1.1).contains(r)));
        assert!(rates.iter().any(|r| *r > 1.02) && rates.iter().any(|r| *r < 0.98));
        let steady = SoundDef {
            pitch_variation: 0.0,
            ..def
        };
        assert_eq!(s.rate_for(&steady), 1.0);
    }

    #[test]
    fn device_probe_never_panics() {
        // Real cpal: no device in CI/containers -> silent; with one -> live.
        let s = AudioSystem::new(assets());
        let _ = s.is_silent();
    }

    /// Wait (in a test) until the background load is done.
    fn wait_for_ra(s: &mut AudioSystem) {
        for _ in 0..500 {
            s.update();
            if s.original_audio_status() != RaStatus::Loading {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("Red Alert audio loader did not finish");
    }

    /// A scratch asset root with a mapping and a fake Red Alert install
    /// built from our own encoder and MIX writer.
    fn ra_root(name: &str) -> (PathBuf, PathBuf) {
        use crate::ra::aud::{Compression, Pcm, encode};
        use crate::ra::mix::{MixFormat, mix_id, write_mix};
        let d = scratch(
            name,
            r#"(sounds: {"ui.click": (file: "audio/sfx/test_click.wav", category: Ui)})"#,
        );
        std::fs::write(
            d.join("audio/ra_mapping.ron"),
            r#"(sounds: {"ui.click": "CLICK.AUD", "unit.move": "MOVE.AUD", "unit.attack": "GONE.AUD"})"#,
        )
        .unwrap();
        let pcm = Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: (0..2000).map(|i| ((i % 50) * 400 - 10000) as i16).collect(),
        };
        let aud = encode(&pcm, Compression::Ima);
        let mix = write_mix(
            &[(mix_id("CLICK.AUD"), &aud), (mix_id("MOVE.AUD"), &aud)],
            MixFormat::Plain,
        );
        let install = d.join("redalert");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join("SOUNDS.MIX"), mix).unwrap();
        (d, install)
    }

    /// WP11.3c: a play turned down to nothing (scale 0) starts nothing: it is not traced, not counted, and does not
    /// take the voice slot of a sound with `max_instances: 1`, so the next real play of it is heard.
    #[test]
    fn a_cue_at_scale_zero_takes_no_voice_slot() {
        let bank = r#"(sounds: {"s": (file: "audio/sfx/test_click.wav", max_instances: 1)})"#;
        let d = scratch("scale0", bank);
        let mut s = mock_at(&d);
        s.set_trace(true);
        s.play_at_scaled("s", [0.0; 3], 0.0);
        assert!(s.take_trace().is_empty());
        assert_eq!(s.stats().played, 0);
        s.play("s");
        assert_eq!(s.take_trace().len(), 1);
        assert_eq!((s.stats().played, s.stats().limited), (1, 0));
    }

    fn mock_at(root: &Path) -> AudioSystem {
        let settings = AudioManagerSettings::<MockBackend> {
            backend_settings: MockBackendSettings { sample_rate: 22050 },
            ..Default::default()
        };
        AudioSystem::with_player(root, Box::new(Live::new(settings).unwrap()))
    }

    #[test]
    fn original_audio_replaces_mapped_events_and_falls_back_for_the_rest() {
        let (d, install) = ra_root("ra_on");
        let mut s = mock_at(&d);
        s.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: install.display().to_string(),
        });
        wait_for_ra(&mut s);
        assert_eq!(s.original_audio_status(), RaStatus::Ready { mapped: 2 });
        // Mapped events have a sound for the positional planner (WP11.3), mapped-but-missing and unmapped do not.
        assert!(s.has_sound("unit.move") && s.has_sound("ui.click"));
        assert!(!s.has_sound("unit.attack") && !s.has_sound("weapon.fire.cannon"));
        // Mapped, with and without a CC0 entry: both play.
        s.play("ui.click");
        s.play("unit.move");
        assert_eq!(s.stats().played, 2);
        assert_eq!(s.stats().unknown, 0);
        // Mapped but missing in the install, no CC0 sound: silence.
        s.play("unit.attack");
        assert_eq!(s.stats().unknown, 1);
        // The browser plays any entry.
        let cat = s.original_audio_catalog().unwrap();
        let entry = cat.find("MOVE.AUD").unwrap().clone();
        assert!(s.play_original_entry(&entry).is_ok());
        assert_eq!(s.stats().played, 3);
        let mut broken = entry.clone();
        broken.size = 10;
        assert!(s.play_original_entry(&broken).is_err());
        std::fs::remove_dir_all(d).ok();
    }

    /// The 18 sound events of the fight (effects.ron), as literals.
    const FIGHT_EVENTS: [&str; 18] = [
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
        "explosion.large",
    ];

    /// The four fight events Red Alert has no sound for (`ra_mapping.ron`).
    const UNMAPPED: [&str; 4] = [
        "weapon.fire.demolition",
        "impact.bullet",
        "impact.precision",
        "impact.miss",
    ];

    /// WP11.3b: the shipped bank (copied) with a fixture Red Alert install that maps every fight event but the
    /// four Red Alert has no sound for. With the original audio on, a mapped event resolves to the Red Alert
    /// sound and the four play the CC0 file; with it off, all 18 play the CC0 file.
    #[test]
    fn the_original_wins_where_mapped_and_the_cc0_fight_sound_plays_otherwise() {
        use crate::ra::aud::{Compression, Pcm, encode};
        use crate::ra::mix::{MixFormat, mix_id, write_mix};
        let bank = std::fs::read_to_string(assets().join("audio/bank.ron")).unwrap();
        let d = scratch("ra_fight", &bank);
        for e in FIGHT_EVENTS {
            let f = format!("audio/sfx/{}.wav", e.replace('.', "_"));
            std::fs::copy(assets().join(&f), d.join(&f)).unwrap();
        }
        let mut mapping = String::from("(sounds: {");
        for e in FIGHT_EVENTS.iter().filter(|e| !UNMAPPED.contains(e)) {
            mapping += &format!("\"{e}\": \"FIGHT.AUD\", ");
        }
        mapping += "})";
        std::fs::write(d.join("audio/ra_mapping.ron"), mapping).unwrap();
        let pcm = Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: (0..2000).map(|i| ((i % 50) * 400 - 10000) as i16).collect(),
        };
        let mix = write_mix(
            &[(mix_id("FIGHT.AUD"), &encode(&pcm, Compression::Ima))],
            MixFormat::Plain,
        );
        let install = d.join("redalert");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join("SOUNDS.MIX"), mix).unwrap();

        let cc0 = |s: &mut AudioSystem, e: &str| {
            let (_, path) = s.resolve(e).unwrap_or_else(|| panic!("{e} has no sound"));
            path == d.join(format!("audio/sfx/{}.wav", e.replace('.', "_")))
        };
        // Off: every fight event is a CC0 sound.
        let mut s = mock_at(&d);
        for e in FIGHT_EVENTS {
            assert!(s.has_sound(e), "{e}");
            assert!(
                cc0(&mut s, e),
                "{e} is not the CC0 sound with the original audio off"
            );
        }
        // On: 14 events are the original, the four unmapped ones stay CC0 and have a sound.
        s.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: install.display().to_string(),
        });
        wait_for_ra(&mut s);
        assert_eq!(s.original_audio_status(), RaStatus::Ready { mapped: 14 });
        s.set_trace(true);
        for e in FIGHT_EVENTS {
            assert!(s.has_sound(e), "{e}");
            let (_, path) = s.resolve(e).unwrap();
            let (def, _) = s.resolve(e).unwrap();
            let bank_def = s.bank.get(e).unwrap().clone();
            if UNMAPPED.contains(&e) {
                assert!(
                    cc0(&mut s, e),
                    "{e} must play the CC0 sound with --ra-audio"
                );
                // The CC0 file keeps the bank's tuning.
                assert_eq!(def, bank_def, "{e}");
            } else {
                assert_eq!(path, ra_key(e), "{e} must be the original");
                // The original plays exactly as before the bank had fight sounds: volume 1, no pitch spread,
                // the default voice cap (WP11.3b sweep).
                assert_eq!(
                    (def.volume, def.pitch_variation, def.max_instances),
                    (1.0, 0.0, crate::bank::DEFAULT_MAX_INSTANCES),
                    "{e}"
                );
                // And none of the CC0 entry's variants (WP11.3c) come with it.
                assert!(def.variants.is_empty(), "{e}");
            }
            s.play(e);
            let gain = s.take_trace().last().unwrap().gain;
            let want = if UNMAPPED.contains(&e) {
                bank_def.volume
            } else {
                1.0
            };
            assert_eq!(gain, want, "{e} gain");
        }
        assert_eq!(s.stats().played, 18);
        assert_eq!(s.stats().unknown, 0);
        std::fs::remove_dir_all(d).ok();
    }

    /// The unit-voice events of the shipped bank, with their files, as literals (WP11.2b; since WP11.2d nine
    /// select lines for Meridian and the three Veyran events of the voice cori). The first three are the
    /// Meridian events, the last three the Veyran ones.
    const VOICE_FILES: [(&str, &[&str]); 6] = [
        (
            "unit.select",
            &[
                "audio/voice/unit_select_ready.wav",
                "audio/voice/unit_select_online.wav",
                "audio/voice/unit_select_standing_by.wav",
                "audio/voice/unit_select_go_ahead.wav",
                "audio/voice/unit_select_listening.wav",
                "audio/voice/unit_select_orders.wav",
                "audio/voice/unit_select_copy_that.wav",
                "audio/voice/unit_select_your_call.wav",
                "audio/voice/unit_select_on_the_line.wav",
            ],
        ),
        (
            "unit.move",
            &[
                "audio/voice/unit_move_moving.wav",
                "audio/voice/unit_move_route_set.wav",
                "audio/voice/unit_move_on_it.wav",
            ],
        ),
        (
            "unit.attack",
            &[
                "audio/voice/unit_attack_engaging.wav",
                "audio/voice/unit_attack_target_locked.wav",
                "audio/voice/unit_attack_firing.wav",
            ],
        ),
        (
            "unit.select.veyran",
            &[
                "audio/voice/cori_unit_select_ready_to_go.wav",
                "audio/voice/cori_unit_select_systems_online.wav",
                "audio/voice/cori_unit_select_standing_by.wav",
                "audio/voice/cori_unit_select_go_ahead.wav",
                "audio/voice/cori_unit_select_listening_in.wav",
                "audio/voice/cori_unit_select_orders_sir.wav",
                "audio/voice/cori_unit_select_copy_sir.wav",
                "audio/voice/cori_unit_select_your_call_sir.wav",
                "audio/voice/cori_unit_select_on_the_line.wav",
            ],
        ),
        (
            "unit.move.veyran",
            &[
                "audio/voice/cori_unit_move_moving_out.wav",
                "audio/voice/cori_unit_move_route_set.wav",
                "audio/voice/cori_unit_move_on_my_way.wav",
            ],
        ),
        (
            "unit.attack.veyran",
            &[
                "audio/voice/cori_unit_attack_opening_fire.wav",
                "audio/voice/cori_unit_attack_target_locked.wav",
                "audio/voice/cori_unit_attack_engaging_now.wav",
            ],
        ),
    ];

    #[test]
    fn pick_variant_takes_any_but_the_last_one() {
        assert_eq!(pick_variant(1, None, 7), 0);
        assert_eq!(pick_variant(1, Some(0), 7), 0);
        assert_eq!(pick_variant(0, None, 7), 0);
        // No last pick: the roll over all of them.
        assert_eq!(
            (0..6).map(|r| pick_variant(3, None, r)).collect::<Vec<_>>(),
            [0, 1, 2, 0, 1, 2]
        );
        // After 1: only 0 and 2.
        assert_eq!(
            (0..4)
                .map(|r| pick_variant(3, Some(1), r))
                .collect::<Vec<_>>(),
            [0, 2, 0, 2]
        );
        assert_eq!(pick_variant(2, Some(0), 12345), 1);
        assert_eq!(pick_variant(2, Some(1), 12345), 0);
        // A stale last pick (the bank lost variants on a reload) is ignored.
        assert!(pick_variant(2, Some(5), 3) < 2);
    }

    /// WP11.2b, WP11.2d: the shipped bank plays one of three (select: nine) lines per voice event of each side,
    /// every one of them over many plays, never the same twice in a row, in category Voice, with the bank's volume.
    #[test]
    fn the_voice_events_pick_their_variants_and_never_repeat_one() {
        let mut s = AudioSystem::silent(assets());
        s.set_trace(true);
        for (event, files) in VOICE_FILES {
            let def = s.bank().get(event).unwrap().clone();
            assert_eq!(def.files().collect::<Vec<_>>(), files, "{event}");
            assert_eq!(def.category, Category::Voice, "{event}");
            assert!(def.original_as_is, "{event}");
            // The shipped tuning, as literals.
            assert_eq!(
                (
                    def.volume,
                    def.max_instances,
                    def.pitch_variation,
                    def.looped
                ),
                (0.95, 1, 0.0, false),
                "{event}"
            );
            let mut seen = BTreeSet::new();
            let mut last = String::new();
            for _ in 0..150 {
                s.play_as(event, Category::Voice);
                let t = s.take_trace().pop().unwrap();
                assert_eq!(t.name, event);
                assert_ne!(t.file, last, "{event} repeated {last}");
                assert!(files.contains(&t.file.as_str()), "{event}: {}", t.file);
                assert_eq!(t.gain, def.volume, "{event}");
                seen.insert(t.file.clone());
                last = t.file;
            }
            assert_eq!(seen.len(), files.len(), "{event}: {seen:?}");
        }
        assert_eq!(s.stats().unknown, 0);
    }

    /// A play that is dropped (here: too far away to hear) picks no variant and does not count as the last one,
    /// so two lines that are heard one after the other always differ.
    #[test]
    fn a_dropped_play_does_not_count_as_the_last_variant() {
        let mut s = AudioSystem::silent(assets());
        s.set_trace(true);
        s.set_listener(Listener::new([0.0; 3], [1.0, 0.0, 0.0], 30.0));
        let mut last = String::new();
        for _ in 0..40 {
            s.play_as("unit.move", Category::Voice);
            let heard = s.take_trace().pop().unwrap().file;
            assert_ne!(heard, last, "the line heard before was repeated");
            last = heard;
            for _ in 0..3 {
                s.play_at("unit.move", [5_000.0, 0.0, 0.0]);
            }
            assert!(s.take_trace().is_empty(), "inaudible plays are dropped");
        }
        assert_eq!(s.stats().inaudible, 120);
    }

    /// A variant that is not on disk warned when the bank loaded and is never picked.
    #[test]
    fn a_missing_variant_is_never_picked() {
        let d = scratch(
            "missing_variant",
            r#"(sounds: {"v": (file: "audio/sfx/test_click.wav",
                variants: ["audio/sfx/gone.wav", "audio/sfx/other.wav"], category: Voice)})"#,
        );
        std::fs::copy(
            d.join("audio/sfx/test_click.wav"),
            d.join("audio/sfx/other.wav"),
        )
        .unwrap();
        let mut s = AudioSystem::silent(&d);
        s.set_trace(true);
        let mut seen = BTreeSet::new();
        for _ in 0..30 {
            s.play("v");
            seen.insert(s.take_trace().pop().unwrap().file);
        }
        assert_eq!(
            seen.into_iter().collect::<Vec<_>>(),
            ["audio/sfx/other.wav", "audio/sfx/test_click.wav"]
        );
        std::fs::remove_dir_all(d).ok();
    }

    /// A mapped original whose bank entry has variants and is *not* `original_as_is` takes the entry's volume, but
    /// plays the Red Alert sound, never one of the bank's files: the `is_original` guard before the pick.
    #[test]
    fn a_mapped_original_with_bank_variants_still_plays_the_original() {
        let (d, install) = ra_root("ra_variants");
        std::fs::write(
            d.join("audio/bank.ron"),
            r#"(sounds: {"unit.move": (file: "audio/sfx/test_click.wav",
                variants: ["audio/sfx/test_click.wav"], volume: 0.5, category: Voice)})"#,
        )
        .unwrap();
        let mut s = mock_at(&d);
        s.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: install.display().to_string(),
        });
        wait_for_ra(&mut s);
        s.set_trace(true);
        for _ in 0..5 {
            s.play_as("unit.move", Category::Voice);
            let t = s.take_trace().pop().unwrap();
            assert_eq!(t.file, "ra-audio:unit.move");
            assert_eq!(t.gain, 0.5, "the bank's volume (not original_as_is)");
        }
        std::fs::remove_dir_all(d).ok();
    }

    /// WP11.2b: with the original audio on, a mapped voice event plays the Red Alert line as-is (volume 1, no
    /// variant), exactly as before; a voice event whose mapped file is not found plays its CC0 lines.
    #[test]
    fn the_original_voice_wins_where_found_and_the_cc0_lines_play_otherwise() {
        use crate::ra::aud::{Compression, Pcm, encode};
        use crate::ra::mix::{MixFormat, mix_id, write_mix};
        let bank = std::fs::read_to_string(assets().join("audio/bank.ron")).unwrap();
        let d = scratch("ra_voice", &bank);
        std::fs::create_dir_all(d.join("audio/voice")).unwrap();
        for (_, files) in VOICE_FILES {
            for f in files {
                std::fs::copy(assets().join(f), d.join(f)).unwrap();
            }
        }
        std::fs::write(
            d.join("audio/ra_mapping.ron"),
            r#"(sounds: {"unit.select": "AWAIT.V01", "unit.move": "GONE.V01"})"#,
        )
        .unwrap();
        let pcm = Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: (0..2000).map(|i| ((i % 50) * 400 - 10000) as i16).collect(),
        };
        let mix = write_mix(
            &[(mix_id("AWAIT.V01"), &encode(&pcm, Compression::Ima))],
            MixFormat::Plain,
        );
        let install = d.join("redalert");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join("SOUNDS.MIX"), mix).unwrap();
        let mut s = mock_at(&d);
        s.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: install.display().to_string(),
        });
        wait_for_ra(&mut s);
        assert_eq!(s.original_audio_status(), RaStatus::Ready { mapped: 1 });
        s.set_trace(true);
        for _ in 0..5 {
            s.play_as("unit.select", Category::Voice);
            let t = s.take_trace().pop().unwrap();
            assert_eq!(t.file, "ra-audio:unit.select");
            assert_eq!(t.gain, 1.0, "the original plays as-is");
        }
        // The move and attack events of the Meridian voice (the select event is the mapped one).
        for (event, files) in &VOICE_FILES[1..3] {
            let volume = s.bank().get(event).unwrap().volume;
            s.play_as(event, Category::Voice);
            let t = s.take_trace().pop().unwrap();
            assert!(files.contains(&t.file.as_str()), "{event}: {}", t.file);
            assert_eq!(t.gain, volume, "{event}");
        }
        assert_eq!(s.stats().played, 7);
        assert_eq!(s.stats().unknown, 0);
        std::fs::remove_dir_all(d).ok();
    }

    /// The 19 announcements of the shipped bank, with their files, as literals (WP11.2c).
    const ANNOUNCE_FILES: [(&str, &str); 19] = [
        (
            "announce.structure_ready",
            "audio/voice/announce_structure_ready.wav",
        ),
        ("announce.unit_ready", "audio/voice/announce_unit_ready.wav"),
        ("announce.building", "audio/voice/announce_building.wav"),
        ("announce.training", "audio/voice/announce_training.wav"),
        ("announce.on_hold", "audio/voice/announce_on_hold.wav"),
        ("announce.cancelled", "audio/voice/announce_cancelled.wav"),
        (
            "announce.base_under_attack",
            "audio/voice/announce_base_under_attack.wav",
        ),
        (
            "announce.harvester_under_attack",
            "audio/voice/announce_harvester_under_attack.wav",
        ),
        ("announce.low_power", "audio/voice/announce_low_power.wav"),
        (
            "announce.insufficient_funds",
            "audio/voice/announce_insufficient_funds.wav",
        ),
        (
            "announce.storage_full",
            "audio/voice/announce_storage_full.wav",
        ),
        ("announce.unit_lost", "audio/voice/announce_unit_lost.wav"),
        (
            "announce.structure_lost",
            "audio/voice/announce_structure_lost.wav",
        ),
        (
            "announce.new_options",
            "audio/voice/announce_new_options.wav",
        ),
        (
            "announce.cannot_deploy",
            "audio/voice/announce_cannot_deploy.wav",
        ),
        ("announce.victory", "audio/voice/announce_victory.wav"),
        ("announce.defeat", "audio/voice/announce_defeat.wav"),
        (
            "announce.structure_sold",
            "audio/voice/announce_structure_sold.wav",
        ),
        ("announce.repairing", "audio/voice/announce_repairing.wav"),
    ];

    /// WP11.2c: the shipped bank has every announcement, one file each, in the Voice category at the volume of
    /// the unit voices (0.95), one at a time, `original_as_is`; without Red Alert files each plays that file
    /// in the voice volume and nothing is unknown.
    #[test]
    fn the_shipped_bank_speaks_every_announcement_without_red_alert_files() {
        let mut s = AudioSystem::silent(assets());
        s.set_trace(true);
        for (event, file) in ANNOUNCE_FILES {
            let def = s.bank().get(event).unwrap().clone();
            assert_eq!(def.files().collect::<Vec<_>>(), [file], "{event}");
            assert_eq!(def.category, Category::Voice, "{event}");
            assert!(def.original_as_is, "{event}");
            assert_eq!(
                (
                    def.volume,
                    def.max_instances,
                    def.pitch_variation,
                    def.looped
                ),
                (0.95, 1, 0.0, false),
                "{event}"
            );
            assert!(assets().join(file).is_file(), "{file} is not on disk");
            assert!(s.has_sound(event), "{event}");
            s.play_as(event, Category::Voice);
            let t = s.take_trace().pop().unwrap();
            assert_eq!((t.file.as_str(), t.gain), (file, 0.95), "{event}");
        }
        assert_eq!(s.stats().unknown, 0);
    }

    /// WP11.2c: with the original audio on, a mapped announcement found in the player's files plays as-is
    /// (volume 1, no bank file); one whose file is not found, and the one with no Red Alert line at all, play
    /// our own line.
    #[test]
    fn the_original_announcement_wins_where_found_and_our_line_plays_otherwise() {
        use crate::ra::aud::{Compression, Pcm, encode};
        use crate::ra::mix::{MixFormat, mix_id, write_mix};
        let bank = std::fs::read_to_string(assets().join("audio/bank.ron")).unwrap();
        let d = scratch("ra_announce", &bank);
        std::fs::create_dir_all(d.join("audio/voice")).unwrap();
        for (_, f) in ANNOUNCE_FILES {
            std::fs::copy(assets().join(f), d.join(f)).unwrap();
        }
        std::fs::write(
            d.join("audio/ra_mapping.ron"),
            r#"(sounds: {"announce.unit_ready": "UNITRDY1.AUD", "announce.base_under_attack": "GONE.AUD"})"#,
        )
        .unwrap();
        let pcm = Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: (0..2000).map(|i| ((i % 50) * 400 - 10000) as i16).collect(),
        };
        let mix = write_mix(
            &[(mix_id("UNITRDY1.AUD"), &encode(&pcm, Compression::Ima))],
            MixFormat::Plain,
        );
        let install = d.join("redalert");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join("SOUNDS.MIX"), mix).unwrap();
        let mut s = mock_at(&d);
        s.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: install.display().to_string(),
        });
        wait_for_ra(&mut s);
        assert_eq!(s.original_audio_status(), RaStatus::Ready { mapped: 1 });
        s.set_trace(true);
        s.play_as("announce.unit_ready", Category::Voice);
        let t = s.take_trace().pop().unwrap();
        assert_eq!(t.file, "ra-audio:announce.unit_ready");
        assert_eq!(t.gain, 1.0, "the original plays as-is");
        for event in [
            "announce.base_under_attack",
            "announce.harvester_under_attack",
        ] {
            s.play_as(event, Category::Voice);
            let t = s.take_trace().pop().unwrap();
            let file = ANNOUNCE_FILES.iter().find(|(e, _)| *e == event).unwrap().1;
            assert_eq!((t.file.as_str(), t.gain), (file, 0.95), "{event}");
        }
        assert_eq!(s.stats().unknown, 0);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn original_audio_with_a_missing_path_keeps_the_cc0_sounds() {
        let (d, _) = ra_root("ra_missing");
        let mut s = mock_at(&d);
        s.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: "/nonexistent".into(),
        });
        wait_for_ra(&mut s);
        assert_eq!(s.original_audio_status(), RaStatus::Ready { mapped: 0 });
        s.play("ui.click");
        assert_eq!(s.stats().played, 1, "CC0 click");
        // Disabled or no path: nothing starts.
        s.enable_original_audio(&RaAudioConfig::default());
        assert_eq!(s.original_audio_status(), RaStatus::Off);
        s.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: " ".into(),
        });
        assert_eq!(s.original_audio_status(), RaStatus::Off);
        // Silent backend: loads, and the API stays a no-op.
        let mut q = AudioSystem::silent(&d);
        q.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: d.join("redalert").display().to_string(),
        });
        wait_for_ra(&mut q);
        q.play("unit.move");
        assert_eq!(q.stats(), Stats::default());
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn original_audio_from_a_wav_folder_wins_over_the_mix() {
        use crate::ra::aud::Pcm;
        use crate::ra::{EntryKind, wav};
        let (d, install) = ra_root("ra_wav");
        // A WAV folder as sf_ra_extract writes it, next to the MIX: CLICK by
        // name, MOVE.AUD by its raw id.
        let folder = install.join("RedAlertSounds").join("SOUNDS.MIX");
        std::fs::create_dir_all(&folder).unwrap();
        let pcm = Pcm {
            sample_rate: 11025,
            channels: 2,
            samples: (0..400).map(|i| (i * 37 % 2000) as i16).collect(),
        };
        std::fs::write(folder.join("CLICK.wav"), wav::write(&pcm)).unwrap();
        let move_id = crate::ra::mix::mix_id("MOVE.AUD");
        std::fs::write(folder.join(format!("#{move_id:08X}.wav")), wav::write(&pcm)).unwrap();
        std::fs::write(folder.join("BAD.wav"), b"RIFF junk").unwrap();
        // Header says more samples than the file holds: listed as broken.
        std::fs::write(folder.join("CUT.wav"), &wav::write(&pcm)[..100]).unwrap();
        // Chunks before `data` that do not fit the 64 KiB scan window.
        let plain = wav::write(&pcm);
        let mut big = plain[..36].to_vec();
        big.extend_from_slice(b"LIST");
        big.extend_from_slice(&70_000u32.to_le_bytes());
        big.resize(big.len() + 70_000, 0);
        big.extend_from_slice(&plain[36..]);
        std::fs::write(folder.join("BIGHDR.wav"), &big).unwrap();
        let mut s = mock_at(&d);
        s.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: install.display().to_string(),
        });
        wait_for_ra(&mut s);
        assert_eq!(s.original_audio_status(), RaStatus::Ready { mapped: 2 });
        let cat = s.original_audio_catalog().unwrap();
        let wav_dir = cat
            .archives
            .iter()
            .find(|a| a.label == "RedAlertSounds/SOUNDS.MIX (WAV folder)")
            .expect("WAV folder listed in the browser");
        assert_eq!(wav_dir.entries.len(), 5);
        let bighdr = wav_dir
            .entries
            .iter()
            .find(|e| e.path.ends_with("BIGHDR.wav"))
            .unwrap();
        assert!(
            matches!(&bighdr.kind, EntryKind::Broken(m) if m == "WAV header larger than 64 KiB"),
            "{:?}",
            bighdr.kind
        );
        for name in ["CLICK.AUD", "MOVE.AUD"] {
            let e = cat.find(name).unwrap();
            assert!(
                matches!(
                    e.kind,
                    EntryKind::Wav {
                        sample_rate: 11025,
                        channels: 2,
                        ..
                    }
                ),
                "{name}"
            );
            assert_eq!(crate::ra::decode_entry(e).unwrap(), pcm);
        }
        assert!(
            wav_dir
                .entries
                .iter()
                .any(|e| matches!(e.kind, EntryKind::Broken(_)))
        );
        s.play("unit.move");
        assert_eq!(s.stats().played, 1);

        // Only the WAV folder (the MIX gone): still loads.
        std::fs::remove_file(install.join("SOUNDS.MIX")).ok();
        let mut q = mock_at(&d);
        q.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: install.join("RedAlertSounds").display().to_string(),
        });
        wait_for_ra(&mut q);
        assert_eq!(q.original_audio_status(), RaStatus::Ready { mapped: 2 });
        std::fs::remove_dir_all(d).ok();
    }

    // ---- dynamic music (WP11.4) ---------------------------------------------

    use crate::music::Mood;

    const THEME_BANK: &str = r#"(sounds: {
        "calm_theme": (file: "audio/sfx/test_click.wav", category: Music, looped: true),
        "combat_theme": (file: "audio/sfx/test_click.wav", category: Music, looped: true),
    })"#;

    /// A scratch root with a mapping and `MAIN.MIX` > `SCORES.MIX` holding the
    /// tracks `ZZTRACK1..n` (made up), `bad` of them damaged (long, cut short).
    fn music_root(name: &str, mapping: &str, tracks: usize, bad: bool) -> (PathBuf, PathBuf) {
        use crate::ra::aud::{Compression, Pcm, encode};
        use crate::ra::mix::{MixFormat, mix_id, write_mix};
        let d = scratch(name, THEME_BANK);
        std::fs::write(d.join("audio/ra_mapping.ron"), mapping).unwrap();
        let pcm = |frames: usize| Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: (0..frames)
                .map(|i| ((i % 50) * 400) as i16 - 10000)
                .collect(),
        };
        let good = encode(&pcm(3000), Compression::Ima);
        let mut long = encode(&pcm(700_000), Compression::Ima);
        long.truncate(crate::ra::LARGE_AUD_BYTES as usize + 1000);
        let names: Vec<String> = (1..=tracks).map(|i| format!("ZZTRACK{i}.AUD")).collect();
        let files: Vec<(u32, &[u8])> = names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let data: &[u8] = if bad && i == 0 { &long } else { &good };
                (mix_id(n), data)
            })
            .collect();
        let scores = write_mix(&files, MixFormat::Plain);
        let install = d.join("redalert");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(
            install.join("MAIN.MIX"),
            write_mix(&[(mix_id("SCORES.MIX"), &scores)], MixFormat::Plain),
        )
        .unwrap();
        (d, install)
    }

    fn ra_on(s: &mut AudioSystem, install: &Path) {
        s.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: install.display().to_string(),
        });
        wait_for_ra(s);
    }

    /// Call the mood logic until it has started a track (the decode runs on a
    /// background thread).
    fn settle(s: &mut AudioSystem, mood: Mood) {
        for _ in 0..2000 {
            s.set_music_mood(mood);
            s.update();
            if s.music.pending.is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the music track did not load");
    }

    fn shipped_music() -> crate::music::MusicConfig {
        AudioConfig::embedded().music
    }

    #[test]
    fn without_red_alert_files_and_with_no_music_in_the_bank_the_music_is_silent_without_a_warning_or_error()
     {
        let (d, _) = music_root("music_off", "(sounds: {})", 3, false);
        let mut s = mock_at(&d);
        s.set_music_config(&shipped_music());
        s.set_music_trace(true);
        for m in [Mood::Calm, Mood::Combat, Mood::Calm] {
            s.set_music_mood(m);
            s.update();
        }
        assert_eq!(s.current_music(), None);
        assert!(s.take_music_trace().is_empty());
        // The path is wrong: the loader finds nothing (its one warning), the music stays silent.
        s.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: d.join("nowhere").display().to_string(),
        });
        wait_for_ra(&mut s);
        s.set_music_mood(Mood::Combat);
        s.update();
        assert_eq!(s.current_music(), None);
        assert!(s.take_music_trace().is_empty());
        // Silent backend takes the same calls.
        let mut q = AudioSystem::silent(&d);
        q.set_music_mood(Mood::Combat);
        q.update();
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn the_default_music_of_the_config_plays_when_there_is_no_red_alert_track() {
        let (d, _) = music_root("music_default", "(sounds: {})", 1, false);
        let mut s = mock_at(&d);
        let mut c = shipped_music();
        c.fallback.calm = vec!["calm_theme".into()];
        c.fallback.combat = vec!["combat_theme".into()];
        s.set_music_config(&c);
        s.set_music_trace(true);
        settle(&mut s, Mood::Calm);
        assert_eq!(s.current_music(), Some("calm_theme"));
        s.set_music_mood(Mood::Calm); // nothing new
        s.update();
        settle(&mut s, Mood::Combat);
        assert_eq!(s.current_music(), Some("combat_theme"));
        assert_eq!(
            s.take_music_trace(),
            vec![
                MusicTrace {
                    mood: Mood::Calm,
                    track: "calm_theme".into()
                },
                MusicTrace {
                    mood: Mood::Combat,
                    track: "combat_theme".into()
                },
            ]
        );
        // A name the bank does not have is silence, not an error.
        c.fallback.calm = vec!["not_in_the_bank".into()];
        s.set_music_config(&c);
        s.set_music_mood(Mood::Calm);
        assert_eq!(s.current_music(), None, "the combat theme fades to silence");
        std::fs::remove_dir_all(d).ok();
    }

    /// WP11.4b: the shipped `audio.ron` and the shipped bank, with no Red Alert files: the calm and combat
    /// playlists pick from our own 9 44.1 kHz stereo Ogg Vorbis tracks in the Music category, decoded on a
    /// background thread.
    #[test]
    fn the_shipped_fallback_music_plays_per_mood_without_red_alert_files() {
        let mut s = mock_system();
        let cfg = shipped_music();
        s.set_music_config(&cfg);
        s.set_music_trace(true);
        let t = Instant::now();
        settle(&mut s, Mood::Calm);
        let calm_load = t.elapsed();
        let calm_pick = s.current_music().expect("a calm track plays").to_string();
        assert!(cfg.fallback.calm.contains(&calm_pick), "{calm_pick}");
        let t = Instant::now();
        settle(&mut s, Mood::Combat);
        let combat_load = t.elapsed();
        let combat_pick = s.current_music().expect("a combat track plays").to_string();
        assert!(cfg.fallback.combat.contains(&combat_pick), "{combat_pick}");
        println!(
            "WP11.4b: first start of {calm_pick} {calm_load:?}, of {combat_pick} {combat_load:?} (background decode)"
        );
        assert_eq!(s.stats().failed, 0);
        assert_eq!(
            s.take_music_trace(),
            vec![
                MusicTrace {
                    mood: Mood::Calm,
                    track: calm_pick,
                },
                MusicTrace {
                    mood: Mood::Combat,
                    track: combat_pick,
                },
            ]
        );
        for name in [
            "music.calm.01",
            "music.calm.02",
            "music.calm.03",
            "music.calm.04",
            "music.combat.01",
            "music.combat.02",
            "music.combat.03",
            "music.combat.04",
            "music.combat.05",
        ] {
            let def = s.bank.get(name).expect("in the shipped bank");
            assert_eq!(def.category, Category::Music, "{name}");
            assert!(!def.looped, "{name}");
            assert_eq!(def.max_instances, 1, "{name}");
            let data = StaticSoundData::from_file(assets().join(&def.file)).expect(&def.file);
            assert_eq!(data.sample_rate, 44_100, "{name}");
        }
    }

    #[test]
    fn red_alert_music_shuffles_the_archive_tracks_and_switches_on_the_mood() {
        let (d, install) = music_root("music_ra", "(sounds: {})", 3, false);
        let mut s = mock_at(&d);
        s.set_music_config(&shipped_music());
        s.set_music_trace(true);
        ra_on(&mut s, &install);
        settle(&mut s, Mood::Calm);
        let first = s.current_music().expect("a track plays").to_string();
        assert!(
            first.starts_with('#') || first.starts_with("ZZTRACK"),
            "{first}"
        );
        let load = s.last_music_load().expect("the load was measured");
        assert_eq!(load.frames, 3000);
        // Calling every frame changes nothing.
        for _ in 0..20 {
            s.set_music_mood(Mood::Calm);
            s.update();
        }
        assert_eq!(s.take_music_trace().len(), 1);
        // Combat: another track (the combat pool has its own shuffle) crossfades in.
        settle(&mut s, Mood::Combat);
        let second = s.current_music().unwrap().to_string();
        let t = s.take_music_trace();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].mood, Mood::Combat);
        assert_eq!(t[0].track, second);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_damaged_track_is_skipped_with_one_warning_and_the_mood_falls_back() {
        // One mapped track, damaged: it fails when decoded, the mood uses the default music.
        let (d, install) = music_root(
            "music_bad",
            r#"(sounds: {}, music: (calm: ["ZZTRACK1"]))"#,
            2,
            true,
        );
        let mut s = mock_at(&d);
        let mut c = shipped_music();
        c.fallback.calm = vec!["calm_theme".into()];
        s.set_music_config(&c);
        ra_on(&mut s, &install);
        for _ in 0..500 {
            s.set_music_mood(Mood::Calm);
            s.update();
            if s.current_music() == Some("calm_theme") {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(s.current_music(), Some("calm_theme"));
        assert_eq!(s.music.warned.len(), 1, "warned once");
        // The combat mood (empty list = both tracks of the archive) is not affected.
        settle(&mut s, Mood::Combat);
        assert!(
            s.current_music().unwrap().contains("ZZTRACK")
                || s.current_music().unwrap().starts_with('#')
        );
        std::fs::remove_dir_all(d).ok();
    }

    /// A spoken line as the output got it: file, gain, offset.
    type Line = (PathBuf, f32, Duration);

    /// A player whose music "ends" when the test says so.
    struct Fake {
        name: Option<String>,
        ended: Arc<std::sync::atomic::AtomicBool>,
        started: Arc<std::sync::Mutex<Vec<String>>>,
        gains: Arc<std::sync::Mutex<Vec<f32>>>,
        /// The spoken lines.
        lines: Arc<std::sync::Mutex<Vec<Line>>>,
    }

    fn fake(
        ended: &Arc<std::sync::atomic::AtomicBool>,
        started: &Arc<std::sync::Mutex<Vec<String>>>,
        gains: &Arc<std::sync::Mutex<Vec<f32>>>,
    ) -> Box<Fake> {
        Box::new(Fake {
            name: None,
            ended: Arc::clone(ended),
            started: Arc::clone(started),
            gains: Arc::clone(gains),
            lines: Arc::default(),
        })
    }

    impl Player for Fake {
        fn play_line(&mut self, path: &Path, gain: f32, offset: Duration) -> Outcome {
            let line = (path.to_path_buf(), gain, offset);
            self.lines.lock().unwrap().push(line);
            Outcome::Played
        }
        fn pause_line(&mut self) {}
        fn resume_line(&mut self) {}
        fn stop_line(&mut self) {}
        fn play(&mut self, _: &Play) -> Outcome {
            Outcome::Played
        }
        fn play_music(&mut self, p: &Play, _: Duration) -> Outcome {
            self.name = Some(p.name.to_string());
            self.ended.store(false, std::sync::atomic::Ordering::SeqCst);
            self.started.lock().unwrap().push(p.name.to_string());
            Outcome::Played
        }
        fn stop_music(&mut self, _: Duration) {
            self.name = None;
        }
        fn set_music_gain(&mut self, g: f32) {
            self.gains.lock().unwrap().push(g);
        }
        fn music_name(&self) -> Option<&str> {
            if self.ended.load(std::sync::atomic::Ordering::SeqCst) {
                None
            } else {
                self.name.as_deref()
            }
        }
        fn playing(&self, _: &str) -> bool {
            false
        }
        fn tick(&mut self) {}
        fn clear_cache(&mut self) {}
        fn inject(&mut self, _: PathBuf, _: StaticSoundData) {}
        fn set_limiter(&mut self, _: f32, _: f32) {}
    }

    #[test]
    fn a_spoken_line_plays_at_voice_times_master_from_its_offset() {
        let player = fake(&Arc::default(), &Arc::default(), &Arc::default());
        let lines = Arc::clone(&player.lines);
        let mut s = AudioSystem::with_player(assets(), player);
        s.set_category_volume(Category::Voice, 0.5);
        s.set_master_volume(0.5);
        s.play_line("audio/line.ogg", Duration::from_millis(1500));
        let want = (
            assets().join("audio/line.ogg"),
            0.25,
            Duration::from_millis(1500),
        );
        assert_eq!(*lines.lock().unwrap(), [want]);
    }

    #[test]
    fn when_a_track_ends_the_next_one_of_the_mood_starts() {
        let (d, install) = music_root("music_next", "(sounds: {})", 3, false);
        let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let started = Arc::new(std::sync::Mutex::new(Vec::new()));
        let gains = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut s = AudioSystem::with_player(&d, fake(&ended, &started, &gains));
        ra_on(&mut s, &install);
        for _ in 0..6 {
            settle(&mut s, Mood::Calm);
            ended.store(true, std::sync::atomic::Ordering::SeqCst); // the track ends
        }
        let seen = started.lock().unwrap().clone();
        assert_eq!(seen.len(), 6, "{seen:?}");
        // No immediate repeat, and each round of three plays every track once.
        assert!(seen.windows(2).all(|w| w[0] != w[1]), "{seen:?}");
        for round in seen.chunks(3) {
            let mut r = round.to_vec();
            r.sort();
            r.dedup();
            assert_eq!(r.len(), 3, "{seen:?}");
        }
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_silent_system_records_the_choice_without_decoding() {
        let (d, install) = music_root("music_silent", "(sounds: {})", 3, false);
        let mut s = AudioSystem::silent(&d);
        s.set_music_trace(true);
        ra_on(&mut s, &install);
        s.set_music_mood(Mood::Calm);
        s.set_music_mood(Mood::Combat);
        let t = s.take_music_trace();
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].mood, t[1].mood), (Mood::Calm, Mood::Combat));
        assert!(s.last_music_load().is_none(), "nothing was decoded");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn music_volume_reaches_a_running_red_alert_track() {
        let (d, install) = music_root("music_vol", "(sounds: {})", 1, false);
        let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let started = Arc::new(std::sync::Mutex::new(Vec::new()));
        let gains = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut s = AudioSystem::with_player(&d, fake(&ended, &started, &gains));
        ra_on(&mut s, &install);
        settle(&mut s, Mood::Calm);
        assert!(s.music.ra_track);
        assert_eq!(started.lock().unwrap().len(), 1);
        s.set_category_volume(Category::Music, 0.25);
        assert_eq!(
            *gains.lock().unwrap(),
            vec![0.25],
            "the running track got the gain"
        );
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn fallback_playlist_shuffles_without_repeats_and_advances_when_track_ends() {
        let bank = r#"(sounds: {
            "calm_a": (file: "audio/sfx/test_click.wav", category: Music, looped: false),
            "calm_b": (file: "audio/sfx/test_click.wav", category: Music, looped: false),
            "calm_c": (file: "audio/sfx/test_click.wav", category: Music, looped: false),
            "solo_loop": (file: "audio/sfx/test_click.wav", category: Music, looped: true),
        })"#;
        let d = scratch("fallback_shuffle", bank);
        let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let started = Arc::new(std::sync::Mutex::new(Vec::new()));
        let gains = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut s = AudioSystem::with_player(&d, fake(&ended, &started, &gains));
        let mut c = shipped_music();
        c.fallback.calm = vec!["calm_a".into(), "calm_b".into(), "calm_c".into()];
        c.fallback.combat = vec!["solo_loop".into()];
        s.set_music_config(&c);
        for _ in 0..6 {
            settle(&mut s, Mood::Calm);
            ended.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        let seen = started.lock().unwrap().clone();
        assert_eq!(seen.len(), 6, "{seen:?}");
        assert!(seen.windows(2).all(|w| w[0] != w[1]), "{seen:?}");
        for round in seen.chunks(3) {
            let mut r = round.to_vec();
            r.sort();
            r.dedup();
            assert_eq!(r.len(), 3, "{seen:?}");
        }
        ended.store(false, std::sync::atomic::Ordering::SeqCst);
        settle(&mut s, Mood::Combat);
        assert_eq!(s.current_music(), Some("solo_loop"));
        assert!(!s.music.auto_advance);
        for _ in 0..5 {
            s.set_music_mood(Mood::Combat);
            s.update();
        }
        assert_eq!(started.lock().unwrap().len(), 7);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn music_volume_and_master_volume_reach_a_running_fallback_track() {
        let bank = r#"(sounds: {
            "calm_theme": (file: "audio/sfx/test_click.wav", volume: 0.5, category: Music, looped: true),
        })"#;
        let d = scratch("fallback_vol", bank);
        let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let started = Arc::new(std::sync::Mutex::new(Vec::new()));
        let gains = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut s = AudioSystem::with_player(&d, fake(&ended, &started, &gains));
        let mut c = shipped_music();
        c.fallback.calm = vec!["calm_theme".into()];
        s.set_music_config(&c);
        settle(&mut s, Mood::Calm);
        assert!(!s.music.ra_track);
        assert_eq!(s.current_music(), Some("calm_theme"));
        s.set_category_volume(Category::Music, 0.4);
        s.set_master_volume(0.5);
        let g = gains.lock().unwrap().clone();
        assert_eq!(g.len(), 2, "{g:?}");
        assert!((g[0] - 0.5 * 0.4).abs() < 1e-6, "{g:?}");
        assert!((g[1] - 0.5 * 0.4 * 0.5).abs() < 1e-6, "{g:?}");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_silent_system_records_fallback_music_without_decoding() {
        let d = scratch("fallback_silent", THEME_BANK);
        let mut s = AudioSystem::silent(&d);
        let mut c = shipped_music();
        c.fallback.calm = vec!["calm_theme".into()];
        c.fallback.combat = vec!["combat_theme".into()];
        s.set_music_config(&c);
        s.set_music_trace(true);
        s.set_music_mood(Mood::Calm);
        s.set_music_mood(Mood::Combat);
        assert!(s.music.pending.is_none());
        assert_eq!(
            s.take_music_trace(),
            vec![
                MusicTrace {
                    mood: Mood::Calm,
                    track: "calm_theme".into(),
                },
                MusicTrace {
                    mood: Mood::Combat,
                    track: "combat_theme".into(),
                },
            ]
        );
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn the_master_volume_multiplies_every_category_and_a_voice_has_its_own() {
        // Four different numbers, so a pair swapped anywhere shows: master 0.5, effects 0.4, interface
        // 1.0 (never set), voices 0.25; the bank entry's own volume is 0.8.
        let mut s = AudioSystem::silent(assets());
        s.set_trace(true);
        s.set_master_volume(0.5);
        s.set_category_volume(Category::Sfx, 0.4);
        s.set_category_volume(Category::Voice, 0.25);
        s.set_category_volume(Category::Music, 0.9);
        s.play("test_click"); // category Sfx
        s.play_as("test_click", Category::Voice);
        s.play_as("test_click", Category::Ui);
        let gains: Vec<f32> = s.take_trace().iter().map(|t| t.gain).collect();
        let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
        assert!(near(gains[0], 0.8 * 0.4 * 0.5), "effects: {gains:?}");
        assert!(near(gains[1], 0.8 * 0.25 * 0.5), "voices: {gains:?}");
        assert!(
            near(gains[2], 0.8 * 0.5),
            "interface, master only: {gains:?}"
        );
        assert_eq!(s.category_volume(Category::Voice), 0.25);
        assert_eq!(s.master_volume(), 0.5);
        assert!(near(s.effective_volume(Category::Music), 0.45));
        // Not a number a volume can be: the default, and never below nothing.
        s.set_master_volume(f32::NAN);
        assert_eq!(s.master_volume(), 1.0);
        s.set_master_volume(-3.0);
        assert_eq!(s.master_volume(), 0.0);
    }

    #[test]
    fn the_master_volume_reaches_a_running_red_alert_track() {
        let (d, install) = music_root("master_vol", "(sounds: {})", 1, false);
        let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let started = Arc::new(std::sync::Mutex::new(Vec::new()));
        let gains = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut s = AudioSystem::with_player(&d, fake(&ended, &started, &gains));
        ra_on(&mut s, &install);
        settle(&mut s, Mood::Calm);
        s.set_category_volume(Category::Music, 0.5);
        s.set_master_volume(0.5);
        assert_eq!(*gains.lock().unwrap(), vec![0.5, 0.25]);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_red_alert_track_fades_to_silence_when_the_new_mood_has_none() {
        // One track, mapped to calm only; combat names a missing track, no fallback.
        let mapping = "(sounds: {}, music: (calm: [\"ZZTRACK1\"], combat: [\"NOT_THERE\"]))";
        let (d, install) = music_root("music_to_silence", mapping, 1, false);
        let mut s = mock_at(&d);
        ra_on(&mut s, &install);
        settle(&mut s, Mood::Calm);
        assert!(s.music.ra_track);
        assert!(s.current_music().is_some());
        settle(&mut s, Mood::Combat);
        assert_eq!(
            s.current_music(),
            None,
            "the calm track must not play through combat"
        );
        assert!(!s.music.ra_track);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn production_reseeding_changes_the_order_tests_stay_fixed() {
        let a = AudioSystem::silent(assets());
        let b = AudioSystem::silent(assets());
        let mut x = a.music.shuffle[0].clone();
        let mut y = b.music.shuffle[0].clone();
        assert_eq!(x.next(8), y.next(8), "fixed seeds without reseeding");
        let mut c = AudioSystem::silent(assets());
        let order = |s: &AudioSystem| {
            let mut sh = s.music.shuffle[0].clone();
            (0..8).map(|_| sh.next(8)).collect::<Vec<_>>()
        };
        let base = order(&c);
        let differs = (1..20u64).any(|k| {
            c.reseed_music(k * 0x1234_5678_9ABC);
            order(&c) != base
        });
        assert!(differs);
    }

    /// Measurement for the PR (not run in CI): three 3-minute stereo 22.05 kHz tracks in a fake SCORES.MIX.
    /// `cargo test --release -p sf_audio music_switch_cost -- --ignored --nocapture`
    #[test]
    #[ignore = "measurement, prints numbers"]
    fn music_switch_cost() {
        use crate::ra::aud::{Compression, Pcm, encode};
        use crate::ra::mix::{MixFormat, mix_id, write_mix};
        let d = scratch("music_cost", THEME_BANK);
        std::fs::write(d.join("audio/ra_mapping.ron"), "(sounds: {})").unwrap();
        let frames = 22050 * 180;
        let pcm = Pcm {
            sample_rate: 22050,
            channels: 2,
            samples: (0..frames * 2)
                .map(|i| (((i / 2) % 97) * 300) as i16 - 14000)
                .collect(),
        };
        let aud = encode(&pcm, Compression::Ima);
        let scores = write_mix(
            &[
                (mix_id("ZZTRACK1.AUD"), &aud),
                (mix_id("ZZTRACK2.AUD"), &aud),
                (mix_id("ZZTRACK3.AUD"), &aud),
            ],
            MixFormat::Plain,
        );
        let install = d.join("redalert");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(
            install.join("MAIN.MIX"),
            write_mix(&[(mix_id("SCORES.MIX"), &scores)], MixFormat::Plain),
        )
        .unwrap();
        println!("track file: {} KiB compressed", aud.len() / 1024);
        let mut s = mock_at(&d);
        s.set_music_config(&shipped_music());
        let t = Instant::now();
        ra_on(&mut s, &install);
        println!(
            "scan + load of the archive (3 tracks, none decoded): {:?}",
            t.elapsed()
        );
        // WP1.16a: the pieces of one decode on this machine (the thread's `decode` time is all of them
        // plus the read of the entry from the file): the IMA decode, and the copy into kira frames.
        let t = Instant::now();
        let decoded = crate::ra::aud::decode(&aud).unwrap();
        let ima = t.elapsed();
        let t = Instant::now();
        let sound = decoded.to_static_sound();
        let frames_copy = t.elapsed();
        drop(decoded);
        let t = Instant::now();
        drop(sound);
        println!(
            "one 3-minute track in pieces: IMA decode {ima:?}, copy into kira frames {frames_copy:?}, \
             free of the {:.0} MiB frames {:?}",
            frames as f64 * 8.0 / 1048576.0,
            t.elapsed()
        );
        let mut worst = Duration::ZERO;
        let mut worst_handover = Duration::ZERO;
        let mut calls = 0;
        // A forced switch every time: calm, combat, calm, ... (the game switches when the fight does).
        for mood in [
            Mood::Calm,
            Mood::Combat,
            Mood::Calm,
            Mood::Combat,
            Mood::Calm,
            Mood::Combat,
            Mood::Calm,
            Mood::Combat,
        ] {
            let started = Instant::now();
            let mut waited = 0;
            loop {
                let t = Instant::now();
                s.set_music_mood(mood);
                s.update();
                let took = t.elapsed();
                worst = worst.max(took);
                calls += 1;
                if s.music.pending.is_none() {
                    // The call that picked the finished track up: `inject`, `play_music`, and the old
                    // track's data dropped from the map.
                    worst_handover = worst_handover.max(took);
                    println!(
                        "  hand-over call (inject + play_music + drop of the old track): {took:?}"
                    );
                    break;
                }
                waited += 1;
                std::thread::sleep(Duration::from_millis(1));
            }
            let l = s.last_music_load().unwrap();
            println!(
                "switch to {}: track ready after {:?} ({} frames, decode thread {:?}, {:.1} MiB in memory, {} frames of waiting)",
                mood.name(),
                started.elapsed(),
                l.frames,
                l.decode,
                l.frames as f64 * 8.0 / 1048576.0,
                waited
            );
        }
        println!(
            "worst main-thread cost of one set_music_mood + update call over {calls} calls: {worst:?}; \
             of the hand-over calls: {worst_handover:?}"
        );
        std::fs::remove_dir_all(d).ok();
    }

    /// Writes a fake install (`MAIN.MIX` > `SCORES.MIX`, three 20-second tones, nothing of Red Alert) to the
    /// directory in `SF_MUSIC_FIXTURE`, to try `sf_game --ra-audio <dir>` by hand.
    #[test]
    #[ignore = "writes a fixture for a manual run"]
    fn write_music_fixture_for_a_manual_run() {
        use crate::ra::aud::{Compression, Pcm, encode};
        use crate::ra::mix::{MixFormat, mix_id, write_mix};
        let dir = PathBuf::from(std::env::var("SF_MUSIC_FIXTURE").expect("SF_MUSIC_FIXTURE"));
        std::fs::create_dir_all(&dir).unwrap();
        let tone = |period: usize| {
            let pcm = Pcm {
                sample_rate: 22050,
                channels: 2,
                samples: (0..22050 * 20 * 2)
                    .map(|i| {
                        if (i / 2 / period).is_multiple_of(2) {
                            6000
                        } else {
                            -6000
                        }
                    })
                    .collect(),
            };
            encode(&pcm, Compression::Ima)
        };
        let (a, b, c) = (tone(60), tone(40), tone(25));
        let scores = write_mix(
            &[
                (mix_id("ZZTRACK1.AUD"), &a),
                (mix_id("ZZTRACK2.AUD"), &b),
                (mix_id("ZZTRACK3.AUD"), &c),
            ],
            MixFormat::Plain,
        );
        std::fs::write(
            dir.join("MAIN.MIX"),
            write_mix(&[(mix_id("SCORES.MIX"), &scores)], MixFormat::Plain),
        )
        .unwrap();
    }
}
