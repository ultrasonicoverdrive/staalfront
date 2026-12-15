//! Verification tests for the 9 committed original Ogg Vorbis music tracks.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sf_music_gen::{Mood, TRACKS, verify_all};

fn assets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

#[test]
fn catalog_has_four_calm_and_five_combat_unique_tracks() {
    assert_eq!(TRACKS.len(), 9);
    let calm = TRACKS.iter().filter(|t| t.mood == Mood::Calm).count();
    let combat = TRACKS.iter().filter(|t| t.mood == Mood::Combat).count();
    assert_eq!(calm, 4);
    assert_eq!(combat, 5);

    let bank_names: BTreeSet<&str> = TRACKS.iter().map(|t| t.bank_name).collect();
    let files: BTreeSet<&str> = TRACKS.iter().map(|t| t.file).collect();
    assert_eq!(bank_names.len(), TRACKS.len(), "duplicate bank_name");
    assert_eq!(files.len(), TRACKS.len(), "duplicate file name");
}

#[test]
fn committed_tracks_pass_integrity_decode_and_loudness_checks() {
    let music_dir = assets_dir().join("audio/music");
    let reports = verify_all(&music_dir).expect("all 9 committed tracks verify cleanly");
    assert_eq!(reports.len(), 9);
}

#[test]
fn bank_and_audio_config_reference_all_nine_tracks() {
    let bank = std::fs::read_to_string(assets_dir().join("audio/bank.ron")).unwrap();
    let cfg = std::fs::read_to_string(assets_dir().join("config/audio.ron")).unwrap();

    assert!(!bank.contains("calm.flac"));
    assert!(!bank.contains("combat.flac"));
    assert!(!bank.contains("\"music.calm\""));
    assert!(!bank.contains("\"music.combat\""));
    assert!(!cfg.contains("\"music.calm\""));
    assert!(!cfg.contains("\"music.combat\""));

    for spec in TRACKS {
        let quoted_id = format!("\"{}\"", spec.bank_name);
        let rel_path = format!("\"audio/music/{}\"", spec.file);
        assert!(
            bank.contains(&quoted_id),
            "missing {} in bank.ron",
            spec.bank_name
        );
        assert!(
            bank.contains(&rel_path),
            "missing {} in bank.ron",
            spec.file
        );
        assert!(
            cfg.contains(&quoted_id),
            "missing {} in audio.ron",
            spec.bank_name
        );
    }
}
