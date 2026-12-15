//! Catalog and integrity/quality verification for Staalfront's 9 original music tracks.
//!
//! Tracks are composed and mastered offline in `tools/sf_music_gen/compose/` using FluidSynth
//! (MuseScore General SF3 + FluidR3 GM SF2), SciPy DSP mastering, and FFmpeg Ogg Vorbis encoding,
//! then committed as 44.1 kHz stereo Vorbis files under `assets/audio/music/*.ogg`.

use std::collections::BTreeSet;
use std::path::Path;

use kira::sound::static_sound::StaticSoundData;

/// Output sample rate of every shipped music file (Hz).
pub const SAMPLE_RATE: u32 = 44_100;
/// Maximum allowed combined size of all 9 committed music files (bytes).
pub const BUDGET_BYTES: u64 = 20_000_000;

/// Music mood bucket matching `sf_audio::Mood`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Calm,
    Combat,
}

impl Mood {
    pub fn name(self) -> &'static str {
        match self {
            Self::Calm => "calm",
            Self::Combat => "combat",
        }
    }
}

/// Pinned metadata and cryptographic hash of one committed music track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackSpec {
    pub bank_name: &'static str,
    pub file: &'static str,
    pub mood: Mood,
    pub bpm: u16,
    pub key: &'static str,
    pub bars: u16,
    pub character: &'static str,
    pub size_bytes: u64,
    pub fnv1a_hash: u64,
}

/// All 9 committed original music tracks (4 Calm + 5 Combat).
pub const TRACKS: &[TrackSpec] = &[
    TrackSpec {
        bank_name: "music.calm.01",
        file: "calm_01_cold_dawn.ogg",
        mood: Mood::Calm,
        bpm: 76,
        key: "D minor",
        bars: 36,
        character: "misty dawn: expressive solo cello, divisi strings, acoustic piano, oboe, harp and distant French horn",
        size_bytes: 1_972_692,
        fnv1a_hash: 0x4e15_4992_36d8_834d,
    },
    TrackSpec {
        bank_name: "music.calm.02",
        file: "calm_02_supply_lines.ogg",
        mood: Mood::Calm,
        bpm: 86,
        key: "A minor",
        bars: 42,
        character: "watchful logistics: pizzicato strings, harp, clarinet and oboe call-and-response, soft brush pulse and piano",
        size_bytes: 2_057_288,
        fnv1a_hash: 0x9047_e7f8_03e5_df8d,
    },
    TrackSpec {
        bank_name: "music.calm.03",
        file: "calm_03_iron_horizon.ogg",
        mood: Mood::Calm,
        bpm: 72,
        key: "C minor",
        bars: 36,
        character: "grim strategic tension: dark contrabass pedal, noble French horn, bassoon, tremolo strings, choir and heartbeat bass drum",
        size_bytes: 2_071_432,
        fnv1a_hash: 0x4c5b_a567_5ccf_79d0,
    },
    TrackSpec {
        bank_name: "music.calm.04",
        file: "calm_04_staging_ground.ogg",
        mood: Mood::Calm,
        bpm: 90,
        key: "E minor",
        bars: 44,
        character: "poised preparation: soft military snare pulse, rhythmic violas, noble French horns, clarinet, piano and violins",
        size_bytes: 2_061_707,
        fnv1a_hash: 0x472e_301c_c053_3176,
    },
    TrackSpec {
        bank_name: "music.combat.01",
        file: "combat_01_steel_advance.ogg",
        mood: Mood::Combat,
        bpm: 126,
        key: "D minor",
        bars: 62,
        character: "armored assault: driving string ostinato, harmonized French horns and trombones, live power kit, picked bass, timpani and taiko",
        size_bytes: 2_112_245,
        fnv1a_hash: 0xec08_d9b7_7044_1425,
    },
    TrackSpec {
        bank_name: "music.combat.02",
        file: "combat_02_breakthrough.ogg",
        mood: Mood::Combat,
        bpm: 134,
        key: "E minor",
        bars: 66,
        character: "mechanized breakthrough: gritty distortion guitars, picked and synth bass, live drum kit, staccato brass and soaring violins",
        size_bytes: 2_051_638,
        fnv1a_hash: 0xca8b_7302_56ce_3654,
    },
    TrackSpec {
        bank_name: "music.combat.03",
        file: "combat_03_siege_line.ogg",
        mood: Mood::Combat,
        bpm: 118,
        key: "C minor",
        bars: 58,
        character: "artillery siege march: concert bass drum, military marching snare, heavy low brass, choir, urgent strings and timpani",
        size_bytes: 2_075_299,
        fnv1a_hash: 0xf912_748b_432f_ccdf,
    },
    TrackSpec {
        bank_name: "music.combat.04",
        file: "combat_04_flank_maneuver.ogg",
        mood: Mood::Combat,
        bpm: 130,
        key: "G minor",
        bars: 64,
        character: "agile tactical skirmish: syncopated fingered bass, crisp drum groove, brisk violas, heroic horn/trumpet lines and violin runs",
        size_bytes: 2_147_926,
        fnv1a_hash: 0x167c_07fd_5518_0758,
    },
    TrackSpec {
        bank_name: "music.combat.05",
        file: "combat_05_iron_front.ogg",
        mood: Mood::Combat,
        bpm: 122,
        key: "A minor",
        bars: 60,
        character: "decisive battle anthem: sweeping violins, bold horns and trumpets, choir, taiko and timpani war drums with chromatic bridge",
        size_bytes: 2_062_583,
        fnv1a_hash: 0xc451_0e6d_749c_612c,
    },
];

/// Decoded measurements for a single verified track.
#[derive(Clone, Debug)]
pub struct TrackReport {
    pub spec: &'static TrackSpec,
    pub size_bytes: u64,
    pub fnv1a_hash: u64,
    pub sample_rate: u32,
    pub duration_s: f64,
    pub rms_mono: f32,
    pub peak: f32,
    pub stereo_diff: f32,
}

/// 64-bit FNV-1a digest.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Verify file existence, exact pinned size & hash, `kira` Vorbis decode, duration, stereo separation,
/// peak headroom, and mood-appropriate mono RMS.
pub fn verify_track(music_dir: &Path, spec: &'static TrackSpec) -> Result<TrackReport, String> {
    let path = music_dir.join(spec.file);
    let raw = std::fs::read(&path).map_err(|e| format!("{}: cannot read: {e}", path.display()))?;
    let size_bytes = raw.len() as u64;
    if size_bytes != spec.size_bytes {
        return Err(format!(
            "{}: size mismatch: got {size_bytes} bytes, expected {}",
            spec.file, spec.size_bytes
        ));
    }
    let fnv1a_hash = fnv1a_64(&raw);
    if fnv1a_hash != spec.fnv1a_hash {
        return Err(format!(
            "{}: FNV-1a mismatch: got 0x{fnv1a_hash:016x}, expected 0x{:016x}",
            spec.file, spec.fnv1a_hash
        ));
    }

    let data = StaticSoundData::from_file(&path)
        .map_err(|e| format!("{}: kira decode failed: {e}", spec.file))?;
    if data.sample_rate != SAMPLE_RATE {
        return Err(format!(
            "{}: sample_rate {} != {SAMPLE_RATE}",
            spec.file, data.sample_rate
        ));
    }
    if data.frames.is_empty() {
        return Err(format!("{}: decoded zero frames", spec.file));
    }
    let duration_s = data.frames.len() as f64 / f64::from(SAMPLE_RATE);
    if !(105.0..=145.0).contains(&duration_s) {
        return Err(format!(
            "{}: duration {duration_s:.2}s outside 105..=145 s",
            spec.file
        ));
    }

    let mut peak = 0.0f32;
    let mut sum_mono_sq = 0.0f64;
    let mut sum_diff_sq = 0.0f64;
    for (idx, frame) in data.frames.iter().enumerate() {
        if !frame.left.is_finite() || !frame.right.is_finite() {
            return Err(format!("{}: non-finite sample at frame {idx}", spec.file));
        }
        peak = peak.max(frame.left.abs()).max(frame.right.abs());
        let mono = 0.5 * (f64::from(frame.left) + f64::from(frame.right));
        let diff = f64::from(frame.left) - f64::from(frame.right);
        sum_mono_sq += mono * mono;
        sum_diff_sq += diff * diff;
    }

    let n = data.frames.len() as f64;
    let rms_mono = (sum_mono_sq / n).sqrt() as f32;
    let stereo_diff = (sum_diff_sq / n).sqrt() as f32;

    if stereo_diff < 0.045 {
        return Err(format!(
            "{}: stereo_diff {stereo_diff:.4} < 0.045 (too narrow / mono)",
            spec.file
        ));
    }
    if !(0.72..=0.91).contains(&peak) {
        return Err(format!("{}: peak {peak:.4} outside 0.72..=0.91", spec.file));
    }
    let rms_range = match spec.mood {
        Mood::Calm => 0.232..=0.270,
        Mood::Combat => 0.268..=0.290,
    };
    if !rms_range.contains(&rms_mono) {
        return Err(format!(
            "{}: mono RMS {rms_mono:.4} outside {:?} for mood {}",
            spec.file,
            rms_range,
            spec.mood.name()
        ));
    }

    Ok(TrackReport {
        spec,
        size_bytes,
        fnv1a_hash,
        sample_rate: data.sample_rate,
        duration_s,
        rms_mono,
        peak,
        stereo_diff,
    })
}

/// Verify all 9 tracks, the total disk budget, and that no stray audio files sit in `music_dir`.
pub fn verify_all(music_dir: &Path) -> Result<Vec<TrackReport>, String> {
    let expected: BTreeSet<&str> = TRACKS.iter().map(|t| t.file).collect();
    let entries = std::fs::read_dir(music_dir)
        .map_err(|e| format!("{}: cannot list directory: {e}", music_dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: read_dir error: {e}", music_dir.display()))?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let lower = name_str.to_ascii_lowercase();
        if (lower.ends_with(".ogg") || lower.ends_with(".flac") || lower.ends_with(".wav"))
            && !expected.contains(name_str.as_ref())
        {
            return Err(format!(
                "{}: unexpected audio file '{name_str}' in music directory",
                music_dir.display()
            ));
        }
    }

    let mut reports = Vec::with_capacity(TRACKS.len());
    let mut total_bytes = 0u64;
    for spec in TRACKS {
        let rep = verify_track(music_dir, spec)?;
        total_bytes += rep.size_bytes;
        reports.push(rep);
    }
    if total_bytes > BUDGET_BYTES {
        return Err(format!(
            "total music size {total_bytes} bytes exceeds budget {BUDGET_BYTES} bytes"
        ));
    }
    Ok(reports)
}
