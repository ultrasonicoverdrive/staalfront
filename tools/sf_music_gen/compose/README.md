# Offline Music Composition & Rendering Pipeline (`sf_music_gen`)

This directory contains the offline composition scripts that synthesize and master the 9 original stereo 44.1 kHz Ogg Vorbis music tracks committed under `assets/audio/music/*.ogg` (4 Calm tracks and 5 Combat tracks, ~2 minutes each).

At runtime, the game and Rust workspace never depend on FluidSynth, FFmpeg, or Python — `sf_audio` decodes the committed `.ogg` files directly through `kira`, while `cargo run -p sf_music_gen` / `cargo test -p sf_music_gen` verifies file sizes, FNV-1a hashes, stereo decode metrics, RMS loudness bounds, and config consistency.

## Pipeline Overview

- `engine.py`: Direct `libfluidsynth.so.3` (`ctypes`) stem synthesizer with:
  - Per-track `TempoMap` rubato/ritardando curves
  - Humanized micro-timing, velocity jitter, legato/re-trigger note clipping, CC11 expression phrasing, delayed CC1 vibrato, and subtle pitch drift
  - Per-stem biquad EQ (high-pass, low-pass, mud cut, presence, air shelf), tape warmth saturation, and stereo orchestra seating with Haas/M-S width
  - Dual procedural stereo convolution reverbs (concert hall + scoring room) via `scipy.signal.fftconvolve`
  - Mastering chain: mood-calibrated EQ, upper-band harmonic air exciter, pre-limiting 16.5 kHz low-pass, sub-120 Hz mono bass centering, stereo bus compression, soft tape knee, 2-block lookahead limiter, Vorbis MDCT true-peak guard loop, and `ffmpeg -c:a libvorbis -q:a 4.5` export.
- `tracks_calm.py`: Score builders for the 4 Calm tracks (`calm_01_cold_dawn` .. `calm_04_staging_ground`).
- `tracks_combat.py`: Score builders for the 5 Combat tracks (`combat_01_steel_advance` .. `combat_05_iron_front`).
- `render_music.py`: Batch renderer, quality auditor (sample rate, stereo width, RMS bounds, crest factor, 6-band spectral check, silence/DC checks), Rust metadata printer, and spectrogram generator.

## System Dependencies (Build/Compose Time Only)

```bash
sudo apt-get install fluidsynth musescore-general-soundfont fluid-soundfont-gm ffmpeg
pip install numpy scipy matplotlib
```

SoundFonts used:
- `/usr/share/sounds/sf3/MuseScore_General.sf3` (MIT)
- `/usr/share/sounds/sf2/FluidR3_GM.sf2` (MIT)

## Regenerating Tracks

Render all 9 tracks and audit metrics:

```bash
python3 tools/sf_music_gen/compose/render_music.py
```

Render a subset (e.g. only calm or a single track) and inspect spectrogram plots in `/tmp/music_audit/`:

```bash
python3 tools/sf_music_gen/compose/render_music.py --only calm_03
```

If regenerated tracks are intentionally modified, update the pinned `(size_bytes, fnv1a_hash)` table printed by `render_music.py` inside `tools/sf_music_gen/src/lib.rs`, verify with `cargo test -p sf_music_gen`, and run `cargo test -p sf_game fx_sound`.
