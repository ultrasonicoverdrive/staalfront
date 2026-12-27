# Positional sound (WP11.3)

Presentation only: nothing here reaches the simulation, so no checksum depends on it. The numbers are in
`assets/config/audio.ron` (read by `sf_audio::config::AudioConfig`, compiled in as the fallback, range-checked when it
is parsed). A file that does not parse or fails a range check gives a warning on stderr and the shipped `spatial`,
`mix` and `positional` (those three fall back together), but keeps the file's `ra_audio` when that section reads on
its own, so a bad tuning number or an older file without the newer sections does not switch the original audio off
(`a_bad_tuning_value_or_a_missing_section_keeps_ra_audio`). The runner's start-up is `fx_sound::start_audio`.

The spatial numbers exist once, in the `AudioSystem`: `FxSound::play_frame` reads `AudioSystem::spatial_params()`
every frame and hands them to `Planner::plan`, so a later `set_spatial_params` (the settings screen, WP11.5) changes
the plan and the output together (`the_planner_follows_spatial_params_set_after_start`).

## 1. One model for volume and pan

`sf_audio::spatial::mix(listener, position, params)` is the only place that works out how loud and where a sound is.
Everything is metres on the ground plane; the height of a source is not heard.

* **Distance**: full volume within `ref_radius_m` of the point the camera looks at, silent beyond `max_radius_m`, a
  squared fade in between.
* **Zoom**: no attenuation while the camera is nearer than `near_distance_m`; farther out the gain is
  `near_distance_m / camera distance`, but never below `min_zoom_gain`.
* **Total gain = distance gain x zoom gain.** The distance gain does not depend on the camera distance and the zoom
  gain never rises with it, so for a fixed position zooming out is never louder (and the audible radius never widens).
* **Pan**: the offset along the camera's right vector over `pan_width_m + pan_growth x camera distance`, times
  `max_pan`. Pan does not change the gain.
* A sound below `audible_gain` is not worth a voice and is dropped.

The listener is rebuilt from the camera every frame in `Runner::frame` (focus, right vector, camera distance).

## 2. From event to sound

Each frame the runner calls `FxSound::play_frame` after `FxPlayer::frame` and after the listener is set:

1. `FxPlayer::shown()` is the events the picture showed in this frame (events not yet due and expired events are not
   in it, so a sound is in step with its flash and a minimised window does not set off a backlog).
2. `FxPlayer::sound_name(event)` is the sound event name of the effect (`weapon.fire.cannon`, `impact.miss`,
   `explosion.large`, ... see `effects.md` section 3); an event without one is not requested at all.
3. `AudioSystem::has_sound(name)`: a name with nothing in the bank and no Red Alert mapping (WP11.7) is **silent**:
   skipped and counted (`silent`), no message, no `unknown` count. Only the CC0 bank and the Red Alert mapping are used;
   since WP11.3b every fight event has a CC0 sound in the bank ("Fight sounds" below), so none of them is silent in the shipped game.
4. `Planner::plan` (`sf_audio::positional`) chooses the playbacks; the runner then calls `AudioSystem::play_at` for
   each, which applies the bank's volume, the category volume (`mix.sfx_volume`, or the player's Effects volume), the master
   volume (WP11.5b) and the same `mix`.

### The planner, per frame

| Step | Rule |
|---|---|
| quiet | gain below `audible_gain` at the listener: dropped (`inaudible`) |
| order | higher `priority` first, then louder (nearer, more zoomed in), then the earlier tick, then the order received; a total order, so the same events always give the same sounds |
| merge | an event with the same sound **and the same tick** within `merge_radius_m` of a playback already chosen is folded into it (`merged`); the playback stays where the louder one is, `Cue::merged` counts them. A volley of 40 rifles in one tick is one sound |
| voice limit | at most `max_per_batch` playbacks of one event per frame, and `max_cues_per_frame` over all (`limited`) |
| spacing | not within `spacing` ticks of the tick the event last played in an earlier frame (`spaced`) |

`spacing = min_spacing_ticks + (far_spacing_ticks - min_spacing_ticks) x (1 - gain)`, rounded: at full volume the
minimum, at the edge of hearing the far value. The gain includes the zoom, so **a farther sound is quieter and also
less frequent, and zooming out makes every sound less frequent**. 20 ticks are a second. The bank's `max_instances`
still caps the voices alive at once (`voices.rs`).

Rules are looked up by event name, then by dotted prefix (`weapon.fire` covers `weapon.fire.bullet`), then the
`fallback`. The shipped values are in `audio.ron`; `the_shipped_audio_ron_is_these_numbers` pins them all.

## Volumes (WP11.5b)

`sf_audio::Category` has four groups: `Sfx`, `Ui`, `Music` and `Voice`. A sound's gain is **its own bank volume x the volume of
its group x the master volume** (`AudioSystem::effective_volume`; `set_master_volume`, `set_category_volume`,
`the_master_volume_multiplies_every_category_and_a_voice_has_its_own`). A group of the bank entry is only the default: the unit
voices are played as `Voice` whatever their entry says (`AudioSystem::play_as`, used by `unit_voice` and the settings screen's test
sounds). The master volume reaches a running Red Alert track like the music volume does
(`the_master_volume_reaches_a_running_red_alert_track`). The interface sounds (`Ui`, also the sound browser) have no slider and
follow the master volume only.

`audio.ron` `mix` gained `master_volume` (default 1.0 when a file leaves it out) and `voice_volume` (written `Some(1.0)`; left
out, the voices follow `sfx_volume`, which is what they did before). Both are range-checked 0 to 2 like the others. These are the
values the game uses until the player moves a slider; the player's choice is in the settings file (`menus.md` "Sound"), resolved
by `settings::SoundSettings::resolve`, and `fx_sound::start_audio_with` applies it at the start (`start_audio` is the same
without settings).

## 3. Tests

* `sf_audio` `config::tests`: the shipped file against literals, the prefix lookup, every refusal of `validate`, a
  broken file, a bad tuning value or missing section that keeps `ra_audio`.
* `sf_audio` `positional::tests`: merge, voice limit, priority, spacing (near vs far, zoom), order independence,
  a tick counter that starts over.
* `sf_game` `fx_sound::tests` run events through `FxPlayer::frame` and `FxSound::play_frame` into a silent
  `AudioSystem` that records what it would play (`set_trace`): each of the 14 kinds of event gets its sound at the
  model's gain and pan, a name with no sound is silent without an `unknown` count, zooming out is never louder for a
  grid of positions, a volley merges, a heavy fight stays inside its budgets and gives the same sounds twice, an
  expired event and a frame shown twice are silent. `start_audio_follows_the_file_on_disk` runs the runner's
  start-up on a scratch `audio.ron` (other pan, volume and spacing) and checks the traced gain and pan and the number
  of cues follow it. The single `play_frame` call in `Runner::frame` is covered by the live run only.

## 3b. Music (WP11.4)

* Mood: shots, hits and deaths within `music.mood.radius_m` (80 m) of the camera focus count 1, 1 and 3. Calm turns to
  combat at a score of 6 within 100 ticks (5 s). Combat turns back to calm after at least 200 ticks and 300 ticks
  (15 s) without a counted event. Ticks are the sim's, 20 per second; the unit tests `sf_audio` `music::tests` and
  `sf_game` `fx_sound::tests` (`a_scripted_fight_switches_the_music_with_hysteresis`, with tick labels) pin it.
* Tracks: `ra_mapping.ron` `music` (empty = every track of `SCORES.MIX`), shuffled per mood, never the same twice in a
  row; the order is seeded per launch (`AudioSystem::new`), fixed in tests. Without Red Alert files or with the switch off: `music.fallback` of `audio.ron` (lists of bank sound names per mood, shuffled with `FallbackTracks`; shipped:
  `music.calm.01`..`04` and `music.combat.01`..`05`, our own music, section 3d; also accepts legacy `Some("...")` or `None` / empty `[]` for silence where running music fades out), no error, no extra warning.
* Loading: both Red Alert tracks and fallback playlist tracks are decoded on a background thread (`"sf_audio music"`) when chosen, alternating into a 2-slot cache (`music.0` / `music.1`) so at most the current track and its crossfading predecessor stay in memory. Measured in a release build on the dev
  laptop (3-minute stereo 22.05 kHz IMA fixture, 3.9 MiB compressed): the archive scan 11 ms for three tracks (none
  decoded), decode 37 to 38 ms per track on the thread, 30.3 MiB in memory per track, and the worst main-thread cost of a
  `set_music_mood` + `update` call 0.12 ms over 80 calls (`music_switch_cost`, an `--ignored` test that prints the numbers).

## 3d. Own music (WP11.4b, expanded to 9 tracks)

Without the player's Red Alert files the game plays 9 original stereo tracks of its own: 4 Calm (`music.calm.01`..`04`) and 5 Combat (`music.combat.01`..`05`) configured in `bank.ron` (category `Music`, `looped: false`, `max_instances: 1`, `volume: 0.7` calm vs `1.0` combat) and listed in `audio.ron` `music.fallback`. With `--ra-audio` and Red Alert tracks
found for the mood, the Red Alert track still wins (section 3b, unchanged: the fallback is only reached when the mood has no
playable Red Alert track). Our music is **originally composed for this project** (`tools/sf_music_gen/compose/`, licence rows
in `assets/LICENSES.md`); nothing is quoted or made to sound like any game's music (B11).

| Track ID | File | Mood | BPM | Key | Bars | Character |
|---|---|---|---|---|---:|---|
| `music.calm.01` | `calm_01_cold_dawn.ogg` | calm | 76 | D minor | 36 | misty dawn: solo cello, divisi strings, acoustic piano, oboe, harp and distant French horn |
| `music.calm.02` | `calm_02_supply_lines.ogg` | calm | 86 | A minor | 42 | watchful logistics: pizzicato strings, harp, clarinet/oboe call-and-response, brush pulse and piano |
| `music.calm.03` | `calm_03_iron_horizon.ogg` | calm | 72 | C minor | 36 | grim strategic tension: contrabass pedal, noble horn, bassoon, tremolo strings, choir and concert bass drum |
| `music.calm.04` | `calm_04_staging_ground.ogg` | calm | 90 | E minor | 44 | poised preparation: restrained military snare, brush pulse, rhythmic violas, French horns, clarinet, piano and violins |
| `music.combat.01` | `combat_01_steel_advance.ogg` | combat | 126 | D minor | 62 | armored assault: driving string ostinato, horns and trombones, power drum kit, picked bass, timpani and taiko |
| `music.combat.02` | `combat_02_breakthrough.ogg` | combat | 134 | E minor | 66 | mechanized breakthrough: distortion guitars, picked/synth bass, live drum kit, staccato brass and soaring violins |
| `music.combat.03` | `combat_03_siege_line.ogg` | combat | 118 | C minor | 58 | artillery siege march: concert bass drum, marching snare, heavy low brass, choir, strings and timpani |
| `music.combat.04` | `combat_04_flank_maneuver.ogg` | combat | 130 | G minor | 64 | agile tactical skirmish: syncopated fingered bass, crisp drum groove, brisk violas, heroic horn/trumpet lines |
| `music.combat.05` | `combat_05_iron_front.ogg` | combat | 122 | A minor | 60 | decisive battle anthem: sweeping violins, bold horns/trumpets, choir, taiko and timpani with chromatic bridge |

(`cargo run -p sf_music_gen -- --table` prints the verified lengths, byte sizes, FNV-1a hashes, RMS, and peaks from `TRACKS`.) Total combined budget is 20,000,000 bytes (`BUDGET_BYTES`).

* **Format**: stereo, 44.1 kHz **Ogg Vorbis** (~2 minutes per track), encoded with FFmpeg `libvorbis` (`-q:a 4.5`). The game decodes the committed `.ogg` files directly via `kira`'s `vorbis`/`ogg` support (`symphonia`, pure Rust; no FluidSynth or FFmpeg required at runtime).
* **Verifier (`tools/sf_music_gen`)**: `cargo run -p sf_music_gen -- --check` (and `cargo test -p sf_music_gen`) verifies exact byte size, 64-bit FNV-1a hash, `kira` decode at `44_100` Hz, duration `105..=145` s, stereo difference `>= 0.045`, peak `0.72..=0.91`, mood RMS (`0.232..=0.270` calm, `0.268..=0.290` combat), total disk budget `<= 20 MB`, no stray music files, and full cross-checks against `bank.ron` and `audio.ron`.
* **Offline composer (`tools/sf_music_gen/compose/`)**: multi-stem synthesis via `libfluidsynth.so.3` using the MIT-licensed `MuseScore_General.sf3` and `FluidR3_GM.sf2` SoundFonts, with `TempoMap` rubato, micro-timing/velocity humanization, CC11 expression curves, delayed CC1 vibrato, per-stem biquad EQ and stereo seating, dual procedural stereo hall/room convolution reverb (`scipy.signal.fftconvolve`), mood-calibrated master EQ + upper-band air exciter, pre-limit 16.5 kHz low-pass, sub-120 Hz mono bass center, stereo bus compression, soft tape knee, 2-block lookahead limiter, and post-Vorbis true-peak verification. (This replaced the earlier integer-synth + VSCO mono FLAC files `calm.flac` / `combat.flac`.)
* **Loudness & playlist shuffle**: all 5 combat tracks are RMS-calibrated near `9_158 / 32_768 = 0.2795` (`fx_sound.rs` `music_combat_rms`), peaking cleanly below `0.90` with `bank.ron` volume `1.0` (calm at `0.7`, ~3 dB quieter). Multi-track fallback playlists use `FallbackTracks` + `fallback_shuffle` (round-robin shuffle without immediate repeats, `reseed_music` in production), play each track with `looped: false` and `auto_advance = true` so track end crossfades automatically to the next shuffled track, while single-track fallback configs obey `def.looped` (keeping compatibility with legacy `Some("...")` / `None`).

## 3c. Fight sounds (WP11.3b)

Every one of the 18 fight sound events (`effects.ron`: the 7 `weapon.fire.*`, 7 `impact.*`, `unit.destroyed.infantry` and
`explosion.small/medium/large`) has an entry in `assets/audio/bank.ron` with a CC0 file in `assets/audio/sfx/`, so the shipped game
is not silent in a fight. The files are **generated by this project** (`tools/sf_sound_gen`, own work, CC0, licence line in
`assets/LICENSES.md`): seeded noise, one-pole filters, exponential envelopes and falling or rising sines, **integer maths only** so the
bytes are the same on every platform. Nothing is sampled from or made to imitate any game (B11).

* **Regenerate**: `cargo run -p sf_sound_gen` writes `assets/audio/sfx/*.wav`; `-- --check` compares the files with a fresh run
  (exit code 1 when one is out of date); `-- --table` prints the table below. A new sound is a recipe and a `SOUNDS` entry in
  `tools/sf_sound_gen/src/lib.rs`, its bank entry, and its pinned hash in `tools/sf_sound_gen/tests/generator.rs`.
* **Format**: mono, 16-bit, 22.05 kHz WAV, 30 files (18 events; six of them have three files each, "Variants" below), 1,015,612 bytes
  together (571,926 before WP11.3c; budget 2 MB, `every_file_is_a_loud_unclipped_mono_wav_of_its_length_and_all_stay_in_budget`; the largest file is
  `explosion_large.wav`, 105,884 bytes, the smallest `impact_bullet*.wav`, 11,068). Every file is normalised to the same
  peak (26000 of 32767), so **the loudness of an event is its bank `volume`** (0.5 to 1.0 since WP11.3c, was 0.125 to 0.35), not the file (a frame of many is capped by the limiter, below).
* **A mapped original plays as it did before this WP** (sweep of PR #122): the 18 bank entries carry `original_as_is: true`, so a Red Alert sound that replaces the event plays as-is, apart from the master limiter: volume 1.0, no pitch spread and the default voice cap, **not** with the bank's volume, pitch spread and `max_instances`, which are tuned for the CC0 file. Without that flag `resolve` would give a mapped original the bank entry's 0.5 to 1.0 (0.125 to 0.35 before WP11.3c) and its cap, and its variants. Other bank entries (`ui.click`) keep handing their volume and category to a mapped original as before. Test `the_original_wins_where_mapped_and_the_cc0_fight_sound_plays_otherwise` checks the resolved definition and the traced gain of all 18 (mapped: volume 1.0, pitch spread 0, cap 8; unmapped: the bank's).
* **Precedence**: unchanged, `AudioSystem::resolve`: with the original audio on and the event mapped in `ra_mapping.ron` the Red Alert
  sound plays (with the bank's volume and category, unless the entry is `original_as_is`, as all 18 fight entries are), otherwise the CC0 sound. The four events Red Alert has no sound for
  (`weapon.fire.demolition`, `impact.bullet`, `impact.precision`, `impact.miss`) play the CC0 sound also with `--ra-audio`.
* **Power (WP11.3c).** Tijmen compared these sounds with the Red Alert originals (switch "Use original audio" in the sandbox fight) on
  15-11-2026: "geluid alles duidelijk zwakker. meer power er in". Two things made them weak: the bank volumes (0.125 to 0.35, where an original plays at 1.0)
  and thin files (a falling sine and filtered noise with no body). Now (a) every recipe has a **sub thump** under its body, a harder first 12 ms (a click
  of full-band noise with no attack), a **rumble** under every boom and, on the loud ones, one to three **slap echoes** (`Mix::slap`, a low-passed copy of the sound 75 to 520 ms later),
  longer files (cannon 0.6 -> 0.8 s, howitzer 1.0 -> 1.3 s, large explosion 2.0 -> 2.4 s); (b) **soft saturation** of the sum (`Mix::drive`: scale to 1.4 to 3.2 times full scale, then a
  cubic soft clip, then back to the file peak), which raises the RMS at the same peak: every file's RMS rose from 2,644-5,737 to 6,569-9,327
  (`every_file_has_power_rms_and_low_end`: RMS >= 6,000 and RMS below 250 Hz >= 4,000 for all 30); (c) the volumes went toward the original's 1.0. Still integer maths, the files deterministic and committed.
  The numbers, measured 18-11-2026 (the RMS is of the whole file, 16-bit units; the last column is the change of RMS x volume, the loudness of a single sound):

| Event | old volume | new volume | file RMS old | file RMS new | RMS x volume, change |
|---|---|---|---|---|---|
| `weapon.fire.bullet` | 0.225 | 0.7 | 2644 | 6838 | +18.1 dB |
| `weapon.fire.precision` | 0.3 | 0.85 | 2891 | 9326 | +19.2 dB |
| `weapon.fire.cannon` | 0.3 | 0.95 | 4394 | 8287 | +15.5 dB |
| `weapon.fire.rocket` | 0.275 | 0.85 | 4377 | 9082 | +16.1 dB |
| `weapon.fire.shell` | 0.275 | 0.85 | 3025 | 7173 | +17.3 dB |
| `weapon.fire.howitzer` | 0.325 | 1.0 | 4795 | 8755 | +15.0 dB |
| `weapon.fire.demolition` | 0.25 | 0.8 | 4244 | 6962 | +14.4 dB |
| `impact.bullet` | 0.15 | 0.55 | 2928 | 7412 | +19.4 dB |
| `impact.precision` | 0.175 | 0.7 | 3163 | 8024 | +20.1 dB |
| `impact.cannon` | 0.25 | 0.85 | 3916 | 7117 | +15.8 dB |
| `impact.rocket` | 0.275 | 0.9 | 3816 | 8247 | +17.0 dB |
| `impact.shell` | 0.25 | 0.85 | 3557 | 8069 | +17.7 dB |
| `impact.demolition` | 0.3 | 1.0 | 4704 | 8522 | +15.6 dB |
| `impact.miss` | 0.125 | 0.5 | 5737 | 7791 | +14.7 dB |
| `unit.destroyed.infantry` | 0.2 | 0.7 | 3433 | 8222 | +18.5 dB |
| `explosion.small` | 0.25 | 0.8 | 3861 | 6698 | +14.9 dB |
| `explosion.medium` | 0.3 | 0.95 | 4328 | 7246 | +14.5 dB |
| `explosion.large` | 0.35 | 1.0 | 3721 | 7288 | +15.0 dB |

  A single sound is now 15 to 20 dB louder in RMS and its peak at the focus is 0.40 to 0.79 of full scale (was 0.10 to 0.28), close to a full-scale original; the loudest
  single sound, `weapon.fire.howitzer`, peaks at 0.793. `every_fight_event_alone_is_audible_and_modest` asserts 0.35 to 0.80 for all 18.
* **Volume against the music (WP11.3c, restates the rule of WP11.3b/11.4b).** The old rule was fight peak <= 0.5 against a combat music peak of 0.531 (about 1 dB of headroom,
  no room to get louder). The music is a steady wall (RMS 0.168 at the default settings: the combat track's RMS 9,158 of 32,768, pinned in `sf_music_gen`
  `RMS_AFTER`, times bank volume 1.0 times `music_volume` 0.6), the fight is bursts, so peak against peak says little. The rule is now, measured on the **steady state**
  of the 20-tank fight (`tank_fight`, from 2 s on to 10 s; the onset, in which the first shots meet an empty load, is left out because it hid the quiet of the steady state in the first version of this WP),
  after the master limiter: **the steady RMS is at least twice what it was before WP11.3c (0.108, measured on commit 37002cf3 with this same harness) and at most 1.8 times the music's**,
  and nothing peaks above the master limiter's ceiling 0.95 (`a_20_tank_fight_is_at_most_1_8_times_the_music`). The name stayed; the fight may now be louder than the music, by 5 dB at most,
  which changes Tijmen's decision 3 of WP11.3b ("not louder than the music"). **Tijmen confirmed it on 18-11-2026** after listening to the release build of PR #157 ("ja en mag 5db hoger zijn").
  To move it later: the number is 1.8 in that test and `max_load_gain` in `audio.ron`.
  Measured 18-11-2026 with the shipped files:

  | 20-tank fight | peak | RMS, steady state (2 s to 10 s) | against 0.108 before | against the music's 0.168 |
  |---|---|---|---|---|
  | before WP11.3c (volumes 0.125-0.35, per-frame limiter 1.2 only; whole fight RMS 0.105) | 0.466 | 0.108 | 1.00 | 0.64 |
  | after, cue limiter only (before the master limiter) | 1.451 | 0.278 | 2.57 | 1.65 |
  | after, with the master limiter | 0.950 | 0.272 | 2.51 | 1.62 |
  | simultaneous 20-tank volley (artificial worst case, bound 2.2 x the music's), with the master limiter | 0.945 | 0.236 | | 1.40 |

  A first version of this WP (a load ceiling of 1.0 with a half-life of 6 ticks and no floor) made the dense fight **quieter** than before: a saturated load frees only 0.109 of gain a tick, so from tick 3 on
  cannon fire played at 0.10 of its volume (was 0.30), a cannon hit at 0.054 (was 0.25), the large explosion at 0.04 (was 0.35), a lone shot ducked its own hit 4 ticks later from 0.85 to about 0.40, and the
  10 s RMS of 0.130 hid all of it because it contained the loud first frame. The reworked limiter is below; `the_cue_limiter_keeps_every_cue_audible_in_a_dense_fight` pins the per-cue shares.
* **Clipping against the music (WP11.3c).** One howitzer peaks at 0.793, the combat music at 0.53 and a unit voice at 0.75; kira does not limit and the sound device cuts a sample above full scale flat. Measured
  (`fight_music_and_voice_together_clip_without_the_master_limiter_and_not_with_it`, at sample accuracy): the 20-tank fight, the loudest 13 s window of `combat_01_steel_advance.ogg` (stereo folded and downsampled 2:1 to 22.05 kHz) at its bank volume times the music volume (0.6) and two voice
  lines at 5 s and 8 s sum to a peak of 1.862 and **1,539 of 286,550 samples above full scale**; through the master limiter the peak is 0.950 and no sample is above full scale. So the earlier text of this section, that a fight peak on a music peak was "a coincidence of two peaks, not a measured clip",
  was wrong: it clips with ordinary loud fights. The fix is a **master limiter on kira's main track** (`sf_audio::limiter`, a kira `Effect` of our own because kira's compressor has a smoothed envelope and lets the first
  milliseconds through): it follows the peak of each frame at once (no attack time) and lets go over `release_ms`, so no output sample is above the `ceiling`; numbers in `audio.ron` `limiter` (ceiling 0.95, release 150 ms; range-checked, pinned,
  `set` on the running effect by `fx_sound::start_audio_with`, test `start_audio_follows_the_file_on_disk`, a missing section gives the same numbers). It limits everything the output plays (fight, music, voices, interface sounds) and
  mapped Red Alert sounds too. The effect is tested on its own (`limiter::tests`: nothing above the ceiling, a quiet signal untouched, the release, the handle) and through `sf_audio::limit_samples`, which runs the same effect over the mixed test signal. Not heard: a limiter with
  no attack can add a little distortion on a sharp transient at the ceiling; the ceiling and release are the numbers to tune by ear.
* **Unit voices and announcements (WP11.3c, A3).** The bank volumes of the six unit-voice events (joe and cori) and the 19 announcements went from 0.35 to **0.95** (pinned: `the_unit_voices_are_heard_over_a_fight_...`, `the_announcements_are_heard_over_a_fight`,
  `unit_voice` tests, `sf_audio` bank tests). The rule is restored: **every voice line's RMS is at least 0.5 (-6 dB) of the steady-state RMS of the 20-tank fight (0.278 before the master limiter)**, and its peak is at most that of the loudest single fight sound (0.793; a voice peaks at 0.754).
  Measured: joe's unit lines 0.147 to 0.303 (0.53 to 1.09 of the fight's RMS; the quietest is `unit_attack_engaging`), cori's 0.216 to 0.366 (0.78 to 1.32), the 19 announcements from 0.173 (0.62). The old rule "above the loudest single sound's RMS" (0.268) is dropped: it held only while every fight sound was quieter than a voice.
* **The cue limiter** (`FxSound::start_cues`; numbers in `audio.ron` `positional`) has three parts, and what it leaves the master limiter catches. Choice made in WP11.3c, after the first version failed (above): a **higher ceiling with a floor and priorities** rather than a shorter half-life
  (a shorter half-life frees more gain per tick but ducks a lone shot's hit more) or a sample-peak model (the master limiter is that). (1) **Per frame**: the cues of one frame are summed (bank volume x category x master x spatial gain, `AudioSystem::gain_at`); above `max_summed_gain` (2.0) all are turned down by the same factor. (2) **Load over time**: the gains started so far fade with a half-life
  of `load_half_life_ticks` (4, 0.2 s) into a *load*, by the sim ticks of the cues; the frame's cues are turned down together so the load stays at or below `max_load_gain` (1.15). (3) **Priority and floor**: a cue of an event whose planner `priority` is at least `protected_priority` (4: deaths and explosions) is not turned down by the load and takes its room first;
  no other cue goes below `min_cue_scale` (0.12) of its own gain. The sum of gains is a pessimistic model (sounds do not peak together), so the ceiling is a loudness budget rather than a clip guard; the master limiter is the clip guard. A mapped original sound is neither counted nor turned down (`a_mapped_original_is_not_counted_and_not_turned_down`,
  `a_mapped_original_is_left_alone_when_the_load_is_full`: with the load full an original still plays at 1.0 and the load does not rise). Measured in the 20-tank fight from tick 40 (`the_cue_limiter_keeps_every_cue_audible_in_a_dense_fight`): cannon fire plays at 0.30 of its own gain (mean, minimum the floor 0.12; first version 0.10), a cannon hit at 0.20 (first version 0.054), the large explosion at tick 100
  at 1.0 (first version 0.04), the medium explosions and the infantry deaths at 1.0; a lone shot and its hit 4 ticks later at 1.0 and 0.79 (first version 0.47). `the_load_limiter_fades_with_its_half_life` pins the arithmetic (1.0, 0.65, the floor 0.12, a protected explosion 1.0, 1.0 after a pause, `reset`). `a_heavy_moment_does_not_clip` (four, eight and all 18 kinds at one moment, repeated four times): 0.719, 0.703 and 0.627
  against 2.505, 4.654 and 7.928 with no limiter (pinned with a tolerance of 0.01 and 0.02). A cue turned down to scale 0 would start a silent voice that takes a `max_instances` slot: `AudioSystem::play_at_scaled` now starts nothing at scale 0 (`a_cue_at_scale_zero_takes_no_voice_slot`); with the floor it cannot happen from the limiter. The new numbers are range-checked (`max_load_gain` in (0, 4], `load_half_life_ticks` 0.5 to 200, `min_cue_scale` in (0, 1]),
  a file from before them loads with the shipped values (`a_file_without_the_limiter_numbers_gets_the_shipped_ones`), and the edges are tested (`the_range_edges_of_the_limiter_numbers`). The limits of the rule are in section 4.
* **Hidden events are audible** (current rule, `fog_look.md`): the audio plays `FxPlayer::shown()`, so a shot or an explosion in the shroud is heard at its distance volume, and with these sounds that is now true in the shipped game. Tijmen may change this ("no sound from what I cannot see"); it is a design choice, not a defect.

### Variants and the six redesigned sounds (WP11.3c)

Tijmen on 15 and 16-11-2026: "de unit destroyed, weapon fire demolition, impact bullet en impact precision en impact miss moeten heel anders", "impact precision moet anders",
"unit destroyed ook", "fire bullet moet overtuigender". Six events got new recipes and **three files each**, played through the bank's `variants` (each play picks one of `file` and `variants`,
never the one before; `pick_variant`, tests `pick_variant_takes_any_but_the_last_one` and, for these six through the game's `play_at`, `the_six_redesigned_sounds_play_their_variants_and_never_repeat`):

| Event | Files (first is `file`) | What it is |
|---|---|---|
| `unit.destroyed.infantry` | `unit_destroyed_infantry.wav`, `_shout`, `_grunt` | a short, rough, **synthesised** pain cry (a glided sawtooth, two formants, slow-noise roughness, saturation; no Piper, no voice data, no speech) then the body falling (thud and sub) and gear (three metal ticks and a rattle): a falling cry, a rising shout cut short, a low grunt |
| `weapon.fire.demolition` | `weapon_fire_demolition.wav`, `_drop`, `_slow` | a heavy satchel set down (thud and canvas), a metal clunk (two tones that do not fit, a tick) and a second small clunk, then a fuse hiss with sparks; dropped from higher, or a lower thud and a longer fuse |
| `impact.bullet` | `impact_bullet.wav`, `_metal`, `_ricochet` | a dry thwack (noise, a thump, a sub) with falling debris grains: into dirt, into metal (a dull ring), and with a short rough ricochet whine |
| `impact.precision` | `impact_precision.wav`, `_deep`, `_slap` | a sharp crack and a heavy thud, nothing tonal above 300 Hz (**no ping**); a bigger thud with a low tail; a slap back |
| `impact.miss` | `impact_miss.wav`, `_far`, `_skip` | a whiz-by that brightens up to a crack as it passes and darkens after it, then a puff of dirt: close, farther (softer crack, longer whiz), close with a bigger puff |
| `weapon.fire.bullet` | `weapon_fire_bullet.wav`, `_mg`, `_heavy` | a sharp report with body, a muzzle blast with low end (a thump and a sub), a mechanical action click and a short outdoor slap: rifle, three quick machine-gun reports, a heavy rifle |

Nothing here is made to imitate a specific game's sound (B11) and nothing was listened to by the author: the table says what each should sound like, and the checks are measurements
(RMS, low end, a spectral peak test for the ping, the band energy of the cry). Measured: the three infantry files have 6,492 to 9,942 RMS between 300 Hz and 2 kHz in their first 150 ms, the old one 3,251;
the old `impact.precision` had a spectral peak-to-mean of 29.2 over 800 Hz to 4 kHz, the new three 11.5, 6.9 and 6.3 (the test's limit is 16). A variant file that is a copy of another fails
`the_six_redesigned_sounds_have_exactly_these_variants_...` (three different hashes). The pitch spread of the entry applies to every variant. **With `--ra-audio`** a mapped original plays as-is (volume 1.0, no pitch spread, the default cap, **and none of the variants**);
of the six, `weapon.fire.bullet` and `unit.destroyed.infantry` are mapped, the other four have no Red Alert sound and always play ours.

| Event | File | Length | Character |
|---|---|---|---|
| `weapon.fire.bullet` | `weapon_fire_bullet.wav` | 0.45 s | rifle: sharp report, muzzle blast with low end, action click, outdoor slap |
| `weapon.fire.bullet` | `weapon_fire_bullet_mg.wav` | 0.5 s | machine gun: three quick reports, each with body, click and slap |
| `weapon.fire.bullet` | `weapon_fire_bullet_heavy.wav` | 0.5 s | heavy rifle: a lower, harder report with more body |
| `weapon.fire.precision` | `weapon_fire_precision.wav` | 0.6 s | harder crack, a heavy body and two echoes |
| `weapon.fire.cannon` | `weapon_fire_cannon.wav` | 0.8 s | deep boom (150 to 40 Hz) with sub, rumble, crack and a slap echo |
| `weapon.fire.rocket` | `weapon_fire_rocket.wav` | 1 s | pop, then a swelling whoosh with a low body that dies away |
| `weapon.fire.shell` | `weapon_fire_shell.wav` | 0.65 s | mid-pitched thump (220 to 75 Hz) with sub and echo, shorter than the cannon |
| `weapon.fire.howitzer` | `weapon_fire_howitzer.wav` | 1.3 s | very deep, long boom (100 to 28 Hz), a sub and three low echoes |
| `weapon.fire.demolition` | `weapon_fire_demolition.wav` | 0.8 s | a heavy satchel set down, a metal clunk, then a fuse hiss with sparks |
| `weapon.fire.demolition` | `weapon_fire_demolition_drop.wav` | 0.8 s | the satchel dropped from higher: a harder thud, an early second clunk, a fuse hiss |
| `weapon.fire.demolition` | `weapon_fire_demolition_slow.wav` | 1 s | a lower thud, a clunk, a slower and longer fuse |
| `impact.bullet` | `impact_bullet.wav` | 0.25 s | dry thwack into dirt, with falling debris |
| `impact.bullet` | `impact_bullet_metal.wav` | 0.25 s | a sharper thwack into metal with a dull ring and a few bits |
| `impact.bullet` | `impact_bullet_ricochet.wav` | 0.25 s | thwack, debris and a short rough ricochet whine |
| `impact.precision` | `impact_precision.wav` | 0.4 s | a sharp crack and a heavy thud, nothing tonal above 300 Hz |
| `impact.precision` | `impact_precision_deep.wav` | 0.5 s | a crack and a bigger, deeper thud with a low tail |
| `impact.precision` | `impact_precision_slap.wav` | 0.5 s | a crack, a thud and a slap back |
| `impact.cannon` | `impact_cannon.wav` | 0.9 s | blast: low body, sub, noise, crack and a tail |
| `impact.rocket` | `impact_rocket.wav` | 1.1 s | bigger blast with a long rumbling tail |
| `impact.shell` | `impact_shell.wav` | 0.75 s | medium blast, shorter and higher than the rocket's |
| `impact.demolition` | `impact_demolition.wav` | 1.5 s | heavy blast (80 to 25 Hz) with a sub and a long rumble |
| `impact.miss` | `impact_miss.wav` | 0.4 s | whiz-by that cracks as it passes, then a puff of dirt |
| `impact.miss` | `impact_miss_far.wav` | 0.45 s | a farther pass: a longer whiz, a softer crack, a puff |
| `impact.miss` | `impact_miss_skip.wav` | 0.45 s | a close pass with a bigger puff of dirt |
| `unit.destroyed.infantry` | `unit_destroyed_infantry.wav` | 0.7 s | a rough falling pain cry, then the body falls and gear rattles |
| `unit.destroyed.infantry` | `unit_destroyed_infantry_shout.wav` | 0.6 s | a short rising shout cut off, a fall, gear |
| `unit.destroyed.infantry` | `unit_destroyed_infantry_grunt.wav` | 0.7 s | a low grunt, a heavy fall, gear |
| `explosion.small` | `explosion_small.wav` | 1 s | small explosion with sub and a short tail |
| `explosion.medium` | `explosion_medium.wav` | 1.5 s | medium explosion with a rumbling tail and echo |
| `explosion.large` | `explosion_large.wav` | 2.4 s | large explosion (80 to 26 Hz), sub, long rumble and echoes |
| `announce.refused` | `announce_refused.wav` | 0.3 s | two short tones, the second lower: a queue command was refused (not a fight sound, `announcements.md` 1a) |

Tests: `sf_sound_gen` `tests/generator.rs` (determinism and a pinned length and hash per file, the committed files equal a fresh run,
each file loud, unclipped, the right length, under budget, each event's bank entry points at its first file and lists the rest as `variants`, `every_file_has_power_rms_and_low_end`, `impact_precision_has_no_ping_in_any_variant`, `the_infantry_death_starts_with_a_cry`, `the_six_redesigned_sounds_have_exactly_these_variants_and_nothing_else_has_any`); `sf_game` `fx_sound::tests`
`every_fight_event_has_a_non_silent_cc0_sound_in_the_shipped_bank` (literal event to file list, volume, the game's own `has_sound`
and trace), `a_20_tank_fight_is_at_most_1_8_times_the_music`; `sf_game` `the_six_redesigned_sounds_play_their_variants_and_never_repeat`; `sf_audio` `the_original_wins_where_mapped_and_the_cc0_fight_sound_plays_otherwise` (now also: a mapped original has no variants).

## 4. Gaps

* Clipping (limiters, rule in section 3c): the **master limiter** on the main track stops any sample above 0.95 (fight, music, voices, interface, mapped originals), tested on the mixed signal of the 20-tank fight, music and voices; the **cue limiter** is a gain model, not sample peak tracking (the load is the sum of gains of what started, faded with one half-life for every sound, a file's tail fades at its own speed), so it is a loudness budget; the numbers come from the 20-tank fight, the volley and the heavy moments against the real files, a real fight is not measured. The summed gain counts a cue that the voice cap (`max_instances`) later drops, so a frame can be turned down more than needed; a mapped original sound is not counted by the cue limiter (the master limiter still holds it); the master limiter has no attack time, so a sharp transient at the ceiling can distort a little, which is not judged by ear; it is not known whether anybody has heard either limiter act (the sandbox fight Tijmen listened to on 12-11-2026 does not show it, and nothing counts it).
* Fight sounds (WP11.3b, WP11.3c): twelve events still have one file, so their only
  variety is `pitch_variation`; six have three files since WP11.3c (the variants above). Not heard by the author (WP11.3c). Tijmen listened to the release build of PR #157 on 18-11-2026 and said "Ja, merge"; the new files and volumes are what he heard. The volumes come from a measured mix, the character of each sound from the table in 3c above.
  Tijmen listened on 12-11-2026 in `sf_game --sandbox --fight` without `--ra-audio` and judged the sounds good (`progress.md`, WP11.3b
  notes). Still open: `weapon.fire.demolition`, since WP11.3c a satchel thrown down and a burning fuse (three variants), for any likeness to a Red Alert sound (B11); Tijmen approved the WP11.3c sounds on 18-11-2026 ("Ja, merge"); whether this one played in the fight he listened to is not recorded. The sim has no event for a structure being hit, so there is no such sound.
* The sim emits no event for a structure placed or finished, or a harvester unloading; nothing was added to `sf_sim`. The replies
  to selecting and ordering a unit are WP11.2 (`voices.md`), raised on the UI side. **Announcements** ("Unit ready", "Base under
  attack", "Power low", ...) are played since WP11.2c (`announcements.md`): raised on the UI side from the snapshot, the shown
  effects events and the sim's refusals, with a brake and a priority; our own Piper lines without Red Alert files, a mapped Red
  Alert line with `--ra-audio`.
* Unit voices (WP11.2b): **no longer silent without Red Alert files.** The bank has three lines per event (Piper voice
  `en_US-joe-medium` through our walkie-talkie filter, `tools/sf_voice_gen`, CC0), picked per play as variants (`variants` in `bank.ron`, never the same twice in a
  row); `voices.md` section 3a. Since WP11.2d `unit.select` has nine lines and the Veyran side has its own voice (cori, the `unit.*.veyran` events); `voices.md` section 3c. Tijmen listened to the filtered lines on 15-11-2026 and judged them good; not yet heard in the game. `building.placed` still has no CC0 sound (no code plays it).
  Music without Red Alert files is WP11.4b, not this WP.
* The volumes are set in the file (`mix`) and, since WP11.5b, on the settings screen's Sound page (see "Volumes").
* `audio.ron` is read once at start; no hot reload.
* A moving unit's sound stops at the place it had when the event happened (no Doppler, no following).
* Music is no longer silent without the player's Red Alert files (WP11.4b, section 3d). Tijmen listened to both tracks on 15-11-2026 (head a0f43ec) and said "muziek is goed". What stays open there: the two own tracks are decoded on the calling thread at the first mood change to each (a hitch of the size
  printed in section 3d, once per track per run); each mood has one track, so the same loop repeats every 68 s of a long fight or build-up; the
  unit voices are WP11.2b, not part of this.
* Red Alert music is decoded whole on a background thread, not streamed from disk: 30 MiB per running track (normally two
  in memory, running + fading; briefly three plus the 16-bit copy when the mood flips back during a fade), and the track starts a
  few tens of milliseconds after the mood changes (the old one plays on until then). A streaming decoder would cut the memory.
* With the shipped empty `music` section of `ra_mapping.ron` calm and combat draw from the same pool of Red Alert tracks, so a mood change plays another track of
  it. Tune by ear in the F1 sound browser and fill the lists in `ra_mapping.ron`.
* The wiring in `Runner::frame` (one `music_frame` call) is covered by the live run only; the pieces it calls are unit-tested.
* The end of a fight and a track change share one fade time (`music.crossfade_ms`).
