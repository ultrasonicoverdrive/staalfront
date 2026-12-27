//! `assets/config/audio.ron`: every tunable of the audio (WP11.3).
//!
//! - `ra_audio`: "Use original Red Alert audio" (WP11.7).
//! - `spatial`: the distance, zoom and pan model of [`crate::spatial`].
//! - `mix`: volumes.
//! - `positional`: which in-game sounds play, how many, how often
//!   ([`crate::positional`]).
//! - `music`: the calm/combat mood and the crossfade (WP11.4, [`crate::music`]).
//! - `voices`: the brake on unit voices (WP11.2, [`crate::voice_brake`]).
//! - `announce`: the brake and the priorities of the status announcements (WP11.2c).
//!
//! The shipped file is also compiled in ([`AudioConfig::embedded`]) and is
//! the fallback when the file on disk is missing or broken, so there are no
//! tuning numbers in Rust. [`AudioConfig::validate`] refuses nonsense; the
//! loader then keeps the shipped tuning numbers (and the file's `ra_audio` if
//! it reads) and returns a warning.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::music::MusicConfig;
use crate::ra::{CONFIG_FILE, RaAudioConfig};
use crate::spatial::SpatialParams;
use crate::voice_brake::VoiceConfig;

/// The shipped `assets/config/audio.ron`, compiled in.
pub const EMBEDDED_CONFIG: &str = include_str!("../../../assets/config/audio.ron");

/// `assets/config/audio.ron`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioConfig {
    #[serde(default)]
    pub ra_audio: RaAudioConfig,
    pub spatial: SpatialConfig,
    pub mix: MixConfig,
    pub positional: PositionalConfig,
    pub music: MusicConfig,
    /// The brake on unit voices (WP11.2).
    pub voices: VoiceConfig,
    /// The status announcements of the base (WP11.2c).
    pub announce: crate::announce_config::AnnounceConfig,
    /// The master limiter on the main track (WP11.3c). Absent in an older file: the numbers of the shipped one.
    #[serde(default)]
    pub limiter: LimiterConfig,
}

/// The master limiter (`limiter::MasterLimiter`): nothing the game plays goes above `ceiling`.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LimiterConfig {
    /// Peak of the output as a share of full scale, in (0, 1].
    pub ceiling: f32,
    /// Milliseconds the turn-down takes to let go (the envelope falls to a third in this time), 1 to 5000.
    pub release_ms: f32,
}

impl Default for LimiterConfig {
    fn default() -> Self {
        LimiterConfig {
            ceiling: 0.95,
            release_ms: 150.0,
        }
    }
}

/// The numbers of [`SpatialParams`], in metres.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpatialConfig {
    /// Full volume within this horizontal distance from the focus.
    pub ref_radius_m: f32,
    /// Silent beyond this horizontal distance from the focus.
    pub max_radius_m: f32,
    /// Camera distance up to which no zoom attenuation applies.
    pub near_distance_m: f32,
    /// Lowest zoom gain (reached when zoomed far out).
    pub min_zoom_gain: f32,
    /// Half-width of the stereo image at zero camera distance.
    pub pan_width_m: f32,
    /// Growth of that half-width per metre of camera distance.
    pub pan_growth: f32,
    /// Largest `|pan|`.
    pub max_pan: f32,
    /// Gain below which a sound is not worth a voice.
    pub audible_gain: f32,
}

impl SpatialConfig {
    pub fn params(&self) -> SpatialParams {
        SpatialParams {
            ref_radius: self.ref_radius_m,
            max_radius: self.max_radius_m,
            near_distance: self.near_distance_m,
            min_zoom_gain: self.min_zoom_gain,
            pan_width: self.pan_width_m,
            pan_growth: self.pan_growth,
            max_pan: self.max_pan,
            audible_gain: self.audible_gain,
        }
    }
}

/// Volumes (linear, `1.0` = the bank's own).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MixConfig {
    /// Multiplies every category (WP11.5b). Absent in a file from before the sound settings: `1.0`.
    #[serde(default = "one")]
    pub master_volume: f32,
    pub sfx_volume: f32,
    pub music_volume: f32,
    /// The unit voices (WP11.2, WP11.5b). Absent in a file from before the sound settings: they follow
    /// `sfx_volume`, as they did when they were part of the effects ([`MixConfig::voice`]).
    #[serde(default)]
    pub voice_volume: Option<f32>,
}

fn default_max_load_gain() -> f32 {
    1.15
}

fn default_load_half_life_ticks() -> f32 {
    4.0
}

fn default_min_cue_scale() -> f32 {
    0.12
}

fn default_protected_priority() -> u8 {
    4
}

fn one() -> f32 {
    1.0
}

impl MixConfig {
    /// The volume of the unit voices.
    pub fn voice(&self) -> f32 {
        self.voice_volume.unwrap_or(self.sfx_volume)
    }
}

/// How one sound event is thinned out (see [`crate::positional`]).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventRule {
    /// Higher goes first when the frame's budget runs out (then the louder).
    pub priority: u8,
    /// Playbacks of this event in one frame, at most.
    pub max_per_batch: u32,
    /// Ticks between two playbacks of this event when it is at full volume.
    pub min_spacing_ticks: u32,
    /// The same when the sound is at the edge of being audible; in between
    /// the spacing grows as the gain falls ("farther away = less often").
    pub far_spacing_ticks: u32,
    /// Events of one tick with this sound within this many metres of a
    /// louder one merge into it.
    pub merge_radius_m: f32,
}

/// Which in-game sounds play and how many.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PositionalConfig {
    /// Playbacks started per frame over all events, at most.
    pub max_cues_per_frame: u32,
    /// The most the playbacks of one frame may add up to in gain (each one's volume x category volume x
    /// master volume x spatial gain), in full-scale units. A frame above it is turned down as a whole
    /// (`FxSound::start_cues`), so a heavy moment does not clip; a frame below it plays unchanged. The
    /// bound holds per frame only: playbacks of frames that overlap in time are not limited together.
    pub max_summed_gain: f32,
    /// The time-aware part of the limiter (WP11.3c): the "load" is the gains of the playbacks of the last
    /// moments, each fading with the half-life below; a new frame is turned down so that the load stays at
    /// or below this (`FxSound::start_cues`). It is what keeps a long, dense fight from clipping when the
    /// sounds overlap in time, which the per-frame bound cannot. In full-scale units like `max_summed_gain`.
    #[serde(default = "default_max_load_gain")]
    pub max_load_gain: f32,
    /// Half-life of the load, in sim ticks (20 a second). The tails of the fight sounds fall to a third in
    /// 0.1 to 0.5 s, so a few ticks.
    #[serde(default = "default_load_half_life_ticks")]
    pub load_half_life_ticks: f32,
    /// The least a cue is turned down to by the load, as a share of its own gain, in (0, 1] (WP11.3c). Without
    /// it a saturated fight would play every new sound at a few percent; with it every sound is heard and the
    /// master limiter ([`LimiterConfig`]) catches the sum.
    #[serde(default = "default_min_cue_scale")]
    pub min_cue_scale: f32,
    /// Cues of an event whose rule has at least this `priority` (deaths and explosions in the shipped file) are
    /// never turned down by the load, only by the per-frame bound: a building exploding in a big fight is heard.
    #[serde(default = "default_protected_priority")]
    pub protected_priority: u8,
    /// The rule of an event that no entry of `events` covers.
    pub fallback: EventRule,
    /// Rules by event name. A rule for `weapon.fire` covers `weapon.fire.bullet`
    /// too; the longest matching name wins.
    pub events: BTreeMap<String, EventRule>,
}

impl PositionalConfig {
    /// The rule of `event`: its own entry, else the nearest enclosing dotted
    /// prefix, else the fallback.
    pub fn rule(&self, event: &str) -> &EventRule {
        let mut name = event;
        loop {
            if let Some(r) = self.events.get(name) {
                return r;
            }
            match name.rfind('.') {
                Some(i) => name = &name[..i],
                None => return &self.fallback,
            }
        }
    }
}

/// Only the `ra_audio` section of the file; the other sections are skipped
/// unread, so it survives a broken or missing tuning section.
#[derive(Deserialize)]
struct RaAudioOnly {
    #[serde(default)]
    ra_audio: RaAudioConfig,
}

impl Default for AudioConfig {
    fn default() -> Self {
        AudioConfig::embedded()
    }
}

impl AudioConfig {
    /// The shipped file. Pinned by tests, so it cannot be broken unnoticed.
    pub fn embedded() -> AudioConfig {
        let c: AudioConfig = ron::from_str(EMBEDDED_CONFIG)
            .unwrap_or_else(|e| panic!("the shipped audio.ron parses: {e}"));
        if let Err(e) = c.validate() {
            panic!("the shipped audio.ron is valid: {e}");
        }
        c
    }

    /// Read `<asset_root>/config/audio.ron`. A missing file gives the
    /// shipped numbers. A file that does not parse or fails
    /// [`validate`](Self::validate) gives the shipped `spatial`, `mix` and
    /// `positional` (those three fall back together) with a warning, but a
    /// readable `ra_audio` of the file is kept: a bad tuning value or an
    /// older file without the newer sections does not turn the player's
    /// original audio off.
    pub fn load(asset_root: &Path) -> (AudioConfig, Option<String>) {
        let path = asset_root.join(CONFIG_FILE);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return (AudioConfig::embedded(), None);
        };
        match Self::parse(&text) {
            Ok(c) => (c, None),
            Err(e) => {
                let mut c = AudioConfig::embedded();
                let kept = match ron::from_str::<RaAudioOnly>(&text) {
                    Ok(r) => {
                        c.ra_audio = r.ra_audio;
                        "; ra_audio of the file kept"
                    }
                    Err(_) => "; ra_audio unreadable too, original audio off",
                };
                let w = format!(
                    "cannot use {}: {e}; using the shipped spatial, mix and positional defaults{kept}",
                    path.display()
                );
                (c, Some(w))
            }
        }
    }

    /// Parse and validate RON text.
    pub fn parse(text: &str) -> Result<AudioConfig, String> {
        let c: AudioConfig = ron::from_str(text).map_err(|e| e.to_string())?;
        c.validate()?;
        Ok(c)
    }

    /// Range checks. The first problem is returned.
    pub fn validate(&self) -> Result<(), String> {
        let s = &self.spatial;
        for (n, v) in [
            ("ref_radius_m", s.ref_radius_m),
            ("max_radius_m", s.max_radius_m),
            ("near_distance_m", s.near_distance_m),
            ("min_zoom_gain", s.min_zoom_gain),
            ("pan_width_m", s.pan_width_m),
            ("pan_growth", s.pan_growth),
            ("max_pan", s.max_pan),
            ("audible_gain", s.audible_gain),
        ] {
            if !v.is_finite() {
                return Err(format!("spatial.{n} is not a finite number"));
            }
        }
        if s.ref_radius_m < 0.0 {
            return Err("spatial.ref_radius_m must not be negative".into());
        }
        if s.max_radius_m <= s.ref_radius_m {
            return Err("spatial.max_radius_m must be larger than ref_radius_m".into());
        }
        if s.near_distance_m <= 0.0 {
            return Err("spatial.near_distance_m must be positive".into());
        }
        if !(s.min_zoom_gain > 0.0 && s.min_zoom_gain <= 1.0) {
            return Err("spatial.min_zoom_gain must be in (0, 1]".into());
        }
        if s.pan_width_m <= 0.0 || s.pan_growth < 0.0 {
            return Err("spatial.pan_width_m must be positive and pan_growth not negative".into());
        }
        if !(0.0..=1.0).contains(&s.max_pan) {
            return Err("spatial.max_pan must be in [0, 1]".into());
        }
        if !(s.audible_gain > 0.0 && s.audible_gain < 1.0) {
            return Err("spatial.audible_gain must be in (0, 1)".into());
        }
        let v = self.mix.master_volume;
        if !(v.is_finite() && (0.0..=2.0).contains(&v)) {
            return Err("mix.master_volume must be in [0, 2]".into());
        }
        let v = self.mix.voice();
        if !(v.is_finite() && (0.0..=2.0).contains(&v)) {
            return Err("mix.voice_volume must be in [0, 2]".into());
        }
        let v = self.mix.sfx_volume;
        if !(v.is_finite() && (0.0..=2.0).contains(&v)) {
            return Err("mix.sfx_volume must be in [0, 2]".into());
        }
        let v = self.mix.music_volume;
        if !(v.is_finite() && (0.0..=2.0).contains(&v)) {
            return Err("mix.music_volume must be in [0, 2]".into());
        }
        self.music.validate()?;
        self.voices.validate()?;
        self.announce.validate()?;
        let p = &self.positional;
        if p.max_cues_per_frame == 0 {
            return Err("positional.max_cues_per_frame must be at least 1".into());
        }
        if !(p.max_summed_gain.is_finite() && p.max_summed_gain > 0.0 && p.max_summed_gain <= 4.0) {
            return Err("positional.max_summed_gain must be in (0, 4]".into());
        }
        if !(p.min_cue_scale.is_finite() && p.min_cue_scale > 0.0 && p.min_cue_scale <= 1.0) {
            return Err("positional.min_cue_scale must be in (0, 1]".into());
        }
        let l = &self.limiter;
        if !(l.ceiling.is_finite() && l.ceiling > 0.0 && l.ceiling <= 1.0) {
            return Err("limiter.ceiling must be in (0, 1]".into());
        }
        if !(l.release_ms.is_finite() && (1.0..=5000.0).contains(&l.release_ms)) {
            return Err("limiter.release_ms must be in [1, 5000]".into());
        }
        if !(p.max_load_gain.is_finite() && p.max_load_gain > 0.0 && p.max_load_gain <= 4.0) {
            return Err("positional.max_load_gain must be in (0, 4]".into());
        }
        if !(p.load_half_life_ticks.is_finite()
            && p.load_half_life_ticks >= 0.5
            && p.load_half_life_ticks <= 200.0)
        {
            return Err("positional.load_half_life_ticks must be in [0.5, 200]".into());
        }
        check_rule("positional.fallback", &p.fallback)?;
        for (name, rule) in &p.events {
            let ok = !name.is_empty()
                && name
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(is_name_byte));
            if !ok {
                return Err(format!(
                    "positional.events: \"{name}\" is not a dotted lower-case event name"
                ));
            }
            check_rule(&format!("positional.events.\"{name}\""), rule)?;
        }
        Ok(())
    }
}

fn is_name_byte(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'
}

fn check_rule(what: &str, r: &EventRule) -> Result<(), String> {
    if r.max_per_batch == 0 {
        return Err(format!("{what}: max_per_batch must be at least 1"));
    }
    if r.far_spacing_ticks < r.min_spacing_ticks {
        return Err(format!(
            "{what}: far_spacing_ticks must not be below min_spacing_ticks"
        ));
    }
    if !(r.merge_radius_m.is_finite() && r.merge_radius_m >= 0.0) {
        return Err(format!("{what}: merge_radius_m must be 0 or more"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(p: u8, max: u32, min_sp: u32, far_sp: u32, merge: f32) -> EventRule {
        EventRule {
            priority: p,
            max_per_batch: max,
            min_spacing_ticks: min_sp,
            far_spacing_ticks: far_sp,
            merge_radius_m: merge,
        }
    }

    /// The shipped file against literals: a changed number fails here.
    #[test]
    fn the_shipped_audio_ron_is_these_numbers() {
        let c = AudioConfig::embedded();
        assert!(!c.ra_audio.enabled && c.ra_audio.path.is_empty());
        assert_eq!(
            c.spatial,
            SpatialConfig {
                ref_radius_m: 25.0,
                max_radius_m: 125.0,
                near_distance_m: 40.0,
                min_zoom_gain: 0.2,
                pan_width_m: 10.0,
                pan_growth: 1.0,
                max_pan: 0.9,
                audible_gain: 0.003,
            }
        );
        assert_eq!(
            c.mix,
            MixConfig {
                master_volume: 1.0,
                sfx_volume: 1.0,
                music_volume: 0.6,
                voice_volume: Some(1.0),
            }
        );
        use crate::music::{EventWeights, MoodConfig};
        assert_eq!(c.music.crossfade_ms, 2500);
        assert_eq!(
            c.music.mood,
            MoodConfig {
                radius_m: 80.0,
                window_ticks: 100,
                enter_score: 6,
                min_hold_ticks: 200,
                calm_after_ticks: 300,
                weights: EventWeights {
                    fire: 1,
                    impact: 1,
                    death: 3
                },
            }
        );
        assert_eq!(
            c.voices,
            VoiceConfig {
                min_gap_ms: 400,
                repeat_gap_ms: 1200
            }
        );
        // The announcements (WP11.2c), as literals: (event, priority, repeat_gap_ms).
        let a = &c.announce;
        assert_eq!(
            (a.min_gap_ms, a.max_wait_ms, a.queue_len, a.settle_ticks),
            (2000, 4000, 4, 100)
        );
        assert_eq!((a.fallback.priority, a.fallback.repeat_gap_ms), (2, 5000));
        let rules: Vec<(&str, u8, u32)> = a
            .events
            .iter()
            .map(|(k, r)| (k.as_str(), r.priority, r.repeat_gap_ms))
            .collect();
        assert_eq!(
            rules,
            [
                ("announce.base_under_attack", 8, 20000),
                ("announce.building", 2, 2000),
                ("announce.cancelled", 2, 2000),
                ("announce.cannot_deploy", 4, 3000),
                ("announce.defeat", 10, 60000),
                ("announce.harvester_under_attack", 7, 15000),
                ("announce.insufficient_funds", 5, 15000),
                ("announce.low_power", 6, 30000),
                ("announce.new_options", 2, 10000),
                ("announce.on_hold", 3, 10000),
                ("announce.refused", 4, 2000),
                ("announce.repairing", 2, 5000),
                ("announce.storage_full", 2, 30000),
                ("announce.structure_lost", 7, 6000),
                ("announce.structure_ready", 3, 2000),
                ("announce.structure_sold", 3, 2000),
                ("announce.training", 2, 2000),
                ("announce.unit_lost", 5, 6000),
                ("announce.unit_ready", 3, 2000),
                ("announce.victory", 10, 60000),
            ]
        );
        assert_eq!(
            c.music.fallback.calm,
            [
                "music.calm.01",
                "music.calm.02",
                "music.calm.03",
                "music.calm.04",
            ]
        );
        assert_eq!(
            c.music.fallback.combat,
            [
                "music.combat.01",
                "music.combat.02",
                "music.combat.03",
                "music.combat.04",
                "music.combat.05",
            ]
        );
        let p = &c.positional;
        assert_eq!(p.max_cues_per_frame, 16);
        assert_eq!(p.max_summed_gain, 2.0);
        assert_eq!(p.max_load_gain, 1.15);
        assert_eq!(p.load_half_life_ticks, 4.0);
        assert_eq!(p.min_cue_scale, 0.12);
        assert_eq!(p.protected_priority, 4);
        assert_eq!(
            c.limiter,
            LimiterConfig {
                ceiling: 0.95,
                release_ms: 150.0
            }
        );
        assert_eq!(p.fallback, rule(1, 3, 1, 6, 6.0));
        let want: Vec<(&str, EventRule)> = vec![
            ("explosion", rule(4, 3, 1, 6, 10.0)),
            ("explosion.large", rule(5, 2, 2, 8, 14.0)),
            ("impact", rule(0, 3, 1, 8, 6.0)),
            ("impact.cannon", rule(1, 3, 1, 8, 6.0)),
            ("impact.demolition", rule(2, 2, 2, 10, 8.0)),
            ("impact.miss", rule(0, 2, 2, 10, 6.0)),
            ("impact.rocket", rule(1, 3, 1, 8, 6.0)),
            ("impact.shell", rule(2, 2, 2, 10, 8.0)),
            ("unit.destroyed", rule(4, 3, 1, 6, 8.0)),
            ("weapon.fire", rule(1, 3, 1, 8, 8.0)),
            ("weapon.fire.cannon", rule(2, 3, 1, 8, 8.0)),
            ("weapon.fire.demolition", rule(3, 2, 2, 10, 10.0)),
            ("weapon.fire.howitzer", rule(3, 2, 2, 10, 10.0)),
            ("weapon.fire.precision", rule(2, 2, 2, 10, 8.0)),
            ("weapon.fire.rocket", rule(2, 3, 1, 8, 8.0)),
            ("weapon.fire.shell", rule(3, 2, 2, 10, 10.0)),
        ];
        let got: Vec<(&str, EventRule)> = p.events.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn the_params_carry_every_field_across() {
        let p = AudioConfig::embedded().spatial.params();
        assert_eq!(p.ref_radius, 25.0);
        assert_eq!(p.max_radius, 125.0);
        assert_eq!(p.near_distance, 40.0);
        assert_eq!(p.min_zoom_gain, 0.2);
        assert_eq!(p.pan_width, 10.0);
        assert_eq!(p.pan_growth, 1.0);
        assert_eq!(p.max_pan, 0.9);
        assert_eq!(p.audible_gain, 0.003);
        assert_eq!(p, SpatialParams::default());
    }

    #[test]
    fn a_rule_is_found_by_name_then_by_prefix_then_the_fallback() {
        let p = AudioConfig::embedded().positional;
        assert_eq!(p.rule("weapon.fire.rocket"), &rule(2, 3, 1, 8, 8.0));
        // no entry of its own: the one for "weapon.fire"
        assert_eq!(p.rule("weapon.fire.bullet"), &rule(1, 3, 1, 8, 8.0));
        assert_eq!(p.rule("explosion.small"), &rule(4, 3, 1, 6, 10.0));
        assert_eq!(p.rule("explosion.large"), &rule(5, 2, 2, 8, 14.0));
        // nothing covers it
        assert_eq!(p.rule("ui.click"), &p.fallback);
        assert_eq!(p.rule("weapon"), &p.fallback);
        // a prefix must end at a dot: "impactor" is not under "impact"
        assert_eq!(p.rule("impactor.x"), &p.fallback);
    }

    fn with(edit: &dyn Fn(&mut AudioConfig)) -> Result<(), String> {
        let mut c = AudioConfig::embedded();
        edit(&mut c);
        c.validate()
    }

    #[test]
    fn nonsense_is_refused() {
        type Edit = Box<dyn Fn(&mut AudioConfig)>;
        let bad: Vec<(&str, Edit)> = vec![
            ("ref", Box::new(|c| c.spatial.ref_radius_m = -1.0)),
            ("max", Box::new(|c| c.spatial.max_radius_m = 25.0)),
            ("near", Box::new(|c| c.spatial.near_distance_m = 0.0)),
            ("floor0", Box::new(|c| c.spatial.min_zoom_gain = 0.0)),
            ("floor2", Box::new(|c| c.spatial.min_zoom_gain = 2.0)),
            ("panw", Box::new(|c| c.spatial.pan_width_m = 0.0)),
            ("maxpan", Box::new(|c| c.spatial.max_pan = 1.5)),
            ("audible", Box::new(|c| c.spatial.audible_gain = 0.0)),
            ("nan", Box::new(|c| c.spatial.pan_growth = f32::NAN)),
            ("vol", Box::new(|c| c.mix.sfx_volume = -0.1)),
            ("mvol", Box::new(|c| c.mix.music_volume = 3.0)),
            ("master", Box::new(|c| c.mix.master_volume = -1.0)),
            ("master nan", Box::new(|c| c.mix.master_volume = f32::NAN)),
            (
                "master inf",
                Box::new(|c| c.mix.master_volume = f32::INFINITY),
            ),
            (
                "voice nan",
                Box::new(|c| c.mix.voice_volume = Some(f32::NAN)),
            ),
            ("voice", Box::new(|c| c.mix.voice_volume = Some(2.5))),
            ("mradius", Box::new(|c| c.music.mood.radius_m = 0.0)),
            ("mwindow", Box::new(|c| c.music.mood.window_ticks = 0)),
            ("mscore", Box::new(|c| c.music.mood.enter_score = 0)),
            ("mcalm", Box::new(|c| c.music.mood.calm_after_ticks = 0)),
            ("mfade", Box::new(|c| c.music.crossfade_ms = 31_000)),
            ("cap", Box::new(|c| c.positional.max_cues_per_frame = 0)),
            ("sum0", Box::new(|c| c.positional.max_summed_gain = 0.0)),
            ("sum5", Box::new(|c| c.positional.max_summed_gain = 5.0)),
            ("min0", Box::new(|c| c.positional.min_cue_scale = 0.0)),
            ("min2", Box::new(|c| c.positional.min_cue_scale = 1.5)),
            ("lim0", Box::new(|c| c.limiter.ceiling = 0.0)),
            ("lim2", Box::new(|c| c.limiter.ceiling = 1.5)),
            ("rel0", Box::new(|c| c.limiter.release_ms = 0.5)),
            ("rel9", Box::new(|c| c.limiter.release_ms = 9000.0)),
            ("load0", Box::new(|c| c.positional.max_load_gain = 0.0)),
            (
                "halfneg",
                Box::new(|c| c.positional.load_half_life_ticks = -3.0),
            ),
            (
                "halfnan",
                Box::new(|c| c.positional.load_half_life_ticks = f32::NAN),
            ),
            ("load5", Box::new(|c| c.positional.max_load_gain = 5.0)),
            (
                "loadnan",
                Box::new(|c| c.positional.max_load_gain = f32::NAN),
            ),
            (
                "half0",
                Box::new(|c| c.positional.load_half_life_ticks = 0.0),
            ),
            (
                "half999",
                Box::new(|c| c.positional.load_half_life_ticks = 999.0),
            ),
            (
                "sumnan",
                Box::new(|c| c.positional.max_summed_gain = f32::NAN),
            ),
            (
                "max0",
                Box::new(|c| c.positional.fallback.max_per_batch = 0),
            ),
            (
                "far<min",
                Box::new(|c| c.positional.fallback.far_spacing_ticks = 0),
            ),
            (
                "merge",
                Box::new(|c| c.positional.fallback.merge_radius_m = -1.0),
            ),
            (
                "name",
                Box::new(|c| {
                    let r = c.positional.fallback;
                    c.positional.events.insert("Weapon..Fire".into(), r);
                }),
            ),
        ];
        for (what, edit) in &bad {
            assert!(with(edit).is_err(), "{what} should be refused");
        }
        assert!(with(&|_| {}).is_ok());
    }

    #[test]
    fn a_broken_file_gives_the_shipped_numbers_and_a_warning() {
        let dir = std::env::temp_dir().join(format!("sf_audio_cfg_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("config")).unwrap();
        std::fs::write(dir.join("config/audio.ron"), "(spatial: (").unwrap();
        let (c, w) = AudioConfig::load(&dir);
        assert_eq!(c, AudioConfig::embedded());
        assert!(
            w.unwrap()
                .contains("positional defaults; ra_audio unreadable too")
        );
        // unknown fields are refused too
        let text = EMBEDDED_CONFIG.replace("sfx_volume: 1.0", "sfx_volume: 1.0, loudness: 3");
        assert!(AudioConfig::parse(&text).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_tuning_value_or_a_missing_section_keeps_ra_audio() {
        let dir = std::env::temp_dir().join(format!("sf_audio_cfg_ra_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("config")).unwrap();
        let ra = "ra_audio: (enabled: true, path: \"/games/ra\"),";
        // an out-of-range number, and an older file with ra_audio only
        for text in [
            format!("({ra} spatial: (max_pan: 7.0), mix: (sfx_volume: 1.0, music_volume: 0.6))"),
            format!("({ra})"),
        ] {
            std::fs::write(dir.join("config/audio.ron"), &text).unwrap();
            let (c, w) = AudioConfig::load(&dir);
            assert!(c.ra_audio.enabled, "{text}");
            assert_eq!(c.ra_audio.path, "/games/ra");
            assert_eq!(c.spatial, AudioConfig::embedded().spatial);
            assert_eq!(c.positional, AudioConfig::embedded().positional);
            assert!(w.unwrap().contains("ra_audio of the file kept"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_file_on_disk_is_the_embedded_one() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let (c, w) = AudioConfig::load(&root);
        assert!(w.is_none());
        assert_eq!(c, AudioConfig::embedded());
    }

    /// WP11.3c: a file from before the limiter numbers (no `max_load_gain`, `load_half_life_ticks`,
    /// `min_cue_scale`, `protected_priority`, no `limiter` section) loads, with the numbers of the shipped file.
    #[test]
    fn a_file_without_the_limiter_numbers_gets_the_shipped_ones() {
        let old: String = EMBEDDED_CONFIG
            .lines()
            .filter(|l| {
                let t = l.trim_start();
                !(t.starts_with("max_load_gain:")
                    || t.starts_with("load_half_life_ticks:")
                    || t.starts_with("min_cue_scale:")
                    || t.starts_with("protected_priority:")
                    || t.starts_with("limiter:"))
            })
            .collect::<Vec<_>>()
            .join(
                "
",
            );
        assert!(!old.contains("max_load_gain:") && !old.contains("limiter:"));
        let c = AudioConfig::parse(&old).unwrap();
        assert_eq!(c, AudioConfig::embedded());
        assert_eq!(c.positional.max_load_gain, 1.15);
        assert_eq!(c.positional.load_half_life_ticks, 4.0);
    }

    /// The edges of the ranges of the limiter numbers: the end values are accepted, just outside is refused.
    #[test]
    fn the_range_edges_of_the_limiter_numbers() {
        let ok = |f: &dyn Fn(&mut AudioConfig)| {
            let mut c = AudioConfig::embedded();
            f(&mut c);
            c.validate()
        };
        assert!(ok(&|c| c.positional.max_load_gain = 4.0).is_ok());
        assert!(ok(&|c| c.positional.max_load_gain = 4.01).is_err());
        assert!(ok(&|c| c.positional.max_load_gain = 0.0).is_err());
        assert!(ok(&|c| c.positional.load_half_life_ticks = 0.5).is_ok());
        assert!(ok(&|c| c.positional.load_half_life_ticks = 200.0).is_ok());
        assert!(ok(&|c| c.positional.load_half_life_ticks = 0.49).is_err());
        assert!(ok(&|c| c.positional.load_half_life_ticks = 200.5).is_err());
        assert!(ok(&|c| c.positional.load_half_life_ticks = -1.0).is_err());
        assert!(ok(&|c| c.positional.load_half_life_ticks = f32::NAN).is_err());
        assert!(ok(&|c| c.positional.min_cue_scale = 1.0).is_ok());
        assert!(ok(&|c| c.positional.min_cue_scale = 0.0).is_err());
        assert!(ok(&|c| c.limiter.ceiling = 1.0).is_ok());
        assert!(ok(&|c| c.limiter.ceiling = 1.01).is_err());
        assert!(ok(&|c| c.limiter.release_ms = 1.0).is_ok());
        assert!(ok(&|c| c.limiter.release_ms = 5000.0).is_ok());
        assert!(ok(&|c| c.limiter.release_ms = 5000.5).is_err());
        assert!(ok(&|c| c.limiter.release_ms = f32::NAN).is_err());
    }

    #[test]
    fn fallback_tracks_accepts_legacy_option_and_list_forms() {
        use crate::music::FallbackTracks;

        let legacy: FallbackTracks =
            ron::from_str(r#"(calm: Some("music.calm"), combat: None)"#).unwrap();
        assert_eq!(legacy.calm, vec!["music.calm"]);
        assert!(legacy.combat.is_empty());

        let mixed: FallbackTracks =
            ron::from_str(r#"(calm: "solo", combat: ["c1", "c2"])"#).unwrap();
        assert_eq!(mixed.calm, vec!["solo"]);
        assert_eq!(mixed.combat, vec!["c1", "c2"]);

        let empty: FallbackTracks = ron::from_str(r#"(calm: [], combat: None)"#).unwrap();
        assert!(empty.calm.is_empty());
        assert!(empty.combat.is_empty());
    }
}
