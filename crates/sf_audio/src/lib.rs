//! Sound, voices and music; no game rules.
//!
//! - [`AudioSystem`]: the entry point. Opens the default output device via
//!   `kira`; without one (CI, containers) it runs **silently**: every call is
//!   accepted and does nothing. A missing sound file is logged once and skipped.
//! - [`bank`]: the sound bank (`assets/audio/bank.ron`): named sounds with
//!   file, base volume, pitch variation, voice limit and category.
//! - [`spatial`]: pure volume/pan maths for positional sound relative to the
//!   camera, including "quieter when zoomed out".
//! - [`config`]: `assets/config/audio.ron`, every tunable of the audio.
//! - [`positional`]: which in-game sounds play (merge, space, limit).
//! - [`voices`]: voice limiting.
//! - [`voice_brake`]: the brake on unit voices (select, move, attack; WP11.2).
//! - [`music`]: the calm/combat mood tracker and the shuffled track order (WP11.4).
//!
//! - [`ra`]: optional original Red Alert audio (WP11.7): MIX/AUD readers,
//!   the event mapping and the sound-browser catalog, loaded on a
//!   background thread by [`AudioSystem::enable_original_audio`].
//!
//! Music crossfades between tracks; positional sounds use `play_at` with a
//! [`Listener`] derived from the camera each frame.

mod announce_config;
pub mod bank;
pub mod config;
pub mod limiter;
mod live;
pub mod music;
pub mod positional;
pub mod ra;
pub mod spatial;
mod system;
pub mod voice_brake;
pub mod voices;

pub use announce_config::{AnnounceConfig, AnnounceRule};
pub use bank::{Bank, BankError, Category, SoundDef};
pub use config::{AudioConfig, LimiterConfig};
pub use limiter::{LimiterHandle, MasterLimiterBuilder, limit_samples};
pub use music::{Mood, MoodTracker};
pub use positional::{Cue, PlanStats, Planner, Request};
pub use spatial::{Listener, Mix, SpatialParams};
pub use system::{
    AudioSystem, BANK_FILE, DEFAULT_CROSSFADE, MusicLoad, MusicTrace, PlayTrace, RaStatus, Stats,
    pick_variant,
};
pub use voice_brake::{VoiceBrake, VoiceConfig};

/// The samples of an audio file as the game decodes it (kira, folded to mono via 0.5 * (left + right)), with its sample rate.
/// For tests that mix real files (the music) with the fight at sample accuracy; `None` when it does not decode.
pub fn decode_mono(path: &std::path::Path) -> Option<(u32, Vec<f32>)> {
    let data = kira::sound::static_sound::StaticSoundData::from_file(path).ok()?;
    Some((
        data.sample_rate,
        data.frames
            .iter()
            .map(|f| 0.5 * (f.left + f.right))
            .collect(),
    ))
}
