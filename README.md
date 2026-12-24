# Staalfront

Staalfront is a real-time strategy game in Rust, built on its own thin engine
(wgpu + winit) with a fully deterministic, headless-testable simulation.
The simulation (`sf_sim`) never touches the GPU, floats, the clock or I/O.

The full plan, architecture and quality rules are in [PLAN.md](PLAN.md).
Project status: phases 0 to 9 are done (foundation, engine, playfield, units, movement, combat,
buildings and power, economy, vision, computer opponent), apart from WP8.2b, which waits for
elevation in the sim, and the parked or conditional AI items; phase 13 (saving) is done too.
Phases 10 (missions and editor), 11 (presentation and UI), 12 (cartoon cutscenes) and 15 (content
and balance) are under way; phase 14 (multiplayer) is parked and phase 16 has not started.
`cargo run --release -p sf_game` opens the start menu (campaign, match, match against the
computer, sandbox); see [docs/progress.md](docs/progress.md) for the state per phase and [PLAN.md](PLAN.md)
§3 for what comes next.

## Build and test

The toolchain is pinned in `rust-toolchain.toml` (rustup installs it on first use).

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
scripts/check-sim-determinism.sh   # rejects f32/f64/HashMap/HashSet in sf_sim
```

## Controls (`sf_game`)

`cargo run -p sf_game` opens the start menu (Campaign, Match, Match against the computer, Computer
level, Sandbox, Load game, Watch last game, Settings, Quit; `docs/rules/menus.md`). To play against the computer at a
level from the command line: `cargo run -p sf_game -- --match m1_ai --ai easy` (levels `easy`, `normal`,
`hard`, `unfair`, from `assets/config/ai_levels.ron`; `docs/rules/ai.md`); any flag that names a run (`--sandbox`, `--match`, `--shots`, ...)
skips it. The sandbox is units and structures of three sides on a generated map. Every key
and button is an action in `assets/config/input.ron`; the player rebinds keys in
**Settings > Keys** (kept in the user's settings file, never in `input.ron`, which also
reloads while the game runs in debug builds). They work at every
zoom, on models and on strategic icons alike. Rules: `docs/rules/selection.md`,
`docs/rules/orders.md` and `docs/rules/cursor.md`. **The cursor shows what a click will do**
(and a right-click does exactly that).

| Input | Does |
|---|---|
| wheel | zoom toward the cursor |
| W A S D / arrows / screen edge, middle mouse drag | pan, grab the ground |
| click | select one of your units or structures |
| drag a rectangle | select your units inside it (structures only by a click) |
| shift + click | add the unit to the selection, or take it out again |
| shift + drag, shift + double-click | add to the selection |
| double-click | select your units of the same kind that are on the screen |
| click on ground | deselect |
| click on an enemy or neutral unit | inspect it (ring and health bar; it never gets orders) |
| ctrl + 1 .. 9 | assign the selection to a group |
| 1 .. 9 | select that group; twice quickly also centres the camera on it |
| right-click | the order the cursor shows: **move** on the ground, **attack** on an enemy (if a selected unit has a weapon), **guard** on one of your own; nothing on ground the units cannot enter (the cursor is a no-go sign) |
| shift + right-click | the same order, queued behind the units' orders |
| F + right-click (hold F) | attack-move: go there and fight on the way (needs a unit with a weapon; A is camera pan left) |
| C, X, H | stop, scatter, hold position |
| mouse at a screen edge | scrolls; the cursor shows the direction (8 arrows) |
| F1, F11 | debug panels, fullscreen |
| F5, F9 | quick save, quick load of the newest saved game **of the running match** (quick save or autosave; a file of another match is only loaded from the menu's **Load game** list); a match only, with no menu open; the files are in `saves/` beside `settings.ron` (`docs/rules/save.md`) |
| Esc | the pause menu (Resume, Quick save, Load game, Restart, Settings, Main menu, Quit); in a scene without menus (`--crowd`, the demo) it quits |

## Engine demo and benchmark (M0)

`sf_demo` is the engine demo: a 1,024 m map (256 x 256 cells of 4 m) with 5,000
wandering units, the test pack's models, minimap, F1 panels and a sound on
clicks. Wheel = zoom toward the cursor, WASD / arrows / screen edge = pan,
middle mouse = grab the ground, F1 = debug panels, F11 = fullscreen, Esc = quit.

```sh
cargo run --release -p sf_demo
```

### Benchmark (M0): for Tijmen on the Windows laptop

Milestone M0 asks for **p99 frame time <= 16.7 ms (60 fps)** over a fixed
camera flight from close-up to the whole map and back with 5,000 units, on the
reference laptop (GTX 1650, 1920 x 1080). The flight takes about 75 seconds.

Before you start: plug the laptop into **mains power**, make sure Windows uses
the **NVIDIA GPU** for the terminal / `sf_demo.exe` (Settings > System >
Display > Graphics, or the NVIDIA control panel), and **close other GPU-heavy
apps** (browsers with video, games, screen recorders). Do not touch the mouse
or keyboard during the flight; the demo ignores camera input while it runs.

In PowerShell, from your clone (the `!` in `C:\Users\Tijmen!\staalfront` is
fine in PowerShell; in cmd it is fine too unless delayed expansion is on):

```powershell
cd C:\Users\Tijmen!\staalfront
cargo run --release -p sf_demo -- --bench
```

It opens in real fullscreen at 1920 x 1080 without vsync, flies the path, writes
**`bench.json` in the folder you ran the command from** (the shell's current
folder, so `C:\Users\Tijmen!\staalfront\bench.json` after the commands above;
`cargo run` does not change it) and quits. To put it somewhere else give
`--out`, for example `--out C:\Users\Tijmen!\bench.json`. It prints a one-line
summary and notes (for example if vsync could not be turned off or the
resolution is not 1080p).

**Paste back:** the whole `bench.json` (about 600 lines) and the last lines the
command printed (`bench: ...`). The important numbers are `frame_ms.p99`,
`gpu_ms` (or "n/a"), `display.actual`, `present.mode`, `criterion.caveats`, and
under `hitches` the slowest frames with the instance buffers created in them.
Since WP1.15 also `sim.tick_ms` (how long the simulation's ticks took on their
own thread; the budget is 50 ms) and `sim.late_publishes` (ticks that were too
late for the picture).

**Run it on the current `main`.** The simulation used to be stepped inside the
frame; since WP1.15 it runs on its own thread, so `frame_ms` no longer contains
it. Numbers from a run before that change are not comparable with numbers after
it, and the M0 number has to be taken with the new code.

If it does not start, set `SF_GPU_TRACE` and run it again: it prints every GPU
start-up step to stderr, so a hang shows where it sits. The game window uses
DX12 on Windows; `WGPU_BACKEND` (`vulkan` or `dx12`) overrides that. An
environment variable lasts for the terminal window you set it in:

| | PowerShell | cmd |
|---|---|---|
| GPU trace | `$env:SF_GPU_TRACE=1` | `set SF_GPU_TRACE=1` |
| Backend | `$env:WGPU_BACKEND="vulkan"` | `set WGPU_BACKEND=vulkan` |
| Remove again | `Remove-Item Env:SF_GPU_TRACE` | `set SF_GPU_TRACE=` |

```powershell
$env:SF_GPU_TRACE=1
$env:WGPU_BACKEND="vulkan"
cargo run --release -p sf_demo -- --bench
```

(bash: `SF_GPU_TRACE=1 WGPU_BACKEND=vulkan cargo run --release -p sf_demo -- --bench`.)

Other flags: `--seconds 30` shorter flight, `--frames 300` fixed number of
frames (smoke test), `--windowed` or `--resolution 1280x720` instead of 1080p
fullscreen, `--present vsync` to measure with vsync on, `--no-reserve` to turn
the instance-buffer pre-allocation off (follow-up 14). `--shots <dir>` (three
screenshots) is the only mode that lets the window be copied out; `--bench`
leaves the surface as it is.

**Hitch log and command record** (WP1.16a, [`docs/rules/hitch_log.md`](docs/rules/hitch_log.md)): `sf_game --match --hitch-log hitch.json
--record play.ron` writes, when the game ends, every frame over 50 ms with its parts (and the exit summary counts the frames over
25 ms) and the commands of the play as an `sf_headless` scenario (`sf_headless play.ron`); `--replay play.ron` feeds a record back into the running
game.

**Save and load** (WP13.1e-3, [`docs/rules/save.md`](docs/rules/save.md) "Saving and loading in the game"): `sf_game --match --save-at 1500 game.sfsave`
saves the match to `game.sfsave` when the world has run 1500 ticks and plays on; `sf_game --load game.sfsave` plays the saved match on from there.

**`--fight`** (WP5.6b) adds an armed skirmish to the crowd: `--bench --fight` is the combat benchmark of M0c (the same
camera path and the same 5,000 units, plus shots, hits, deaths, wrecks and smoke where the path looks), and `--fight --shots <dir>
--shots-tick 330` takes the screenshots of it. How to run M0c and what to read in its JSON: [`docs/bench/README.md`](docs/bench/README.md).

## Original Red Alert audio (optional)

Staalfront ships only its own CC0 sounds. If you own Red Alert, it can play
the original sound effects, voices and music instead, read at runtime from **your own files**;
nothing of Red Alert is ever part of Staalfront.

1. Get the game files. EA released Red Alert as freeware in 2008; the official
   freeware download (the two CD images) or an existing install both work.
   The files Staalfront reads are the `.mix` archives (for example `MAIN.MIX`
   from the CD image, or `REDALERT.MIX` from an install); copy them, or the
   whole install, into one directory.
2. Point Staalfront at that directory, either for one run with
   `sf_game --ra-audio <directory>`, or permanently in
   `assets/config/audio.ron`: `ra_audio: (enabled: true, path: "<directory>")`.
   In the game, **Settings > Sound** has the switch **Use original audio** (On / Off) and shows the folder. Run once with
   `--ra-audio <directory>` and click On there: the folder is remembered in your settings file and the switch is on from
   then on. The flag wins over the saved setting for the run it is given. If the files are not found the page says so and the
   game keeps its own sounds. Only the folder you typed is stored; nothing of the Red Alert files is copied or saved. The same
   page has the volumes: Master, Music, Effects and Unit voices, 0 to 100 % in steps of 5.
3. Which original sound plays for which event is set in
   `assets/audio/ra_mapping.ron`. The F1 panel's *Sound browser* lists every
   archive and sound found, plays them, and shows the names (or `#id`s) to put
   in the mapping.

The same switch turns on the original **music** (dynamic: calm or combat). The
mood follows the fight on screen: a few shots stay calm, a real skirmish near the
camera turns the music to combat, and it returns to calm only after a quiet
spell (the numbers are in the `music` section of `assets/config/audio.ron`).
Without a mapping, every mood plays the tracks of the music archive
(`SCORES.MIX`, found inside `MAIN.MIX` on the CD, or as a `SCORES.MIX` or
`#E39A0C20` folder in an extracted WAV folder), shuffled, one after the other.
With the shipped empty `music` section in `assets/audio/ra_mapping.ron`,
calm and combat therefore play the same tracks until you map them: play the
tracks in the F1 *Sound browser*, then list the names (or `#id`s) you want for
each mood, for example `music: (calm: ["#1A2B3C4D"], combat: ["#0A0B0C0D", "#0E0F1011"])`.
A track is decoded when it is about to play (on a background thread, about 30 MiB of memory for a three-minute track), never all at once. Without the
files, or with the switch off, the default music plays: our own shuffled playlists of original tracks
(`music.calm.01`..`04` and `music.combat.01`..`05` of the sound bank, configured by `music.fallback` in `audio.ron`).

The **unit voices** are part of this: with the switch on, your selected, moving and attacking units answer
(`unit.select`, `unit.move`, `unit.attack` in `ra_mapping.ron`), one voice at a time and not on every click (the gaps
are in the `voices` section of `audio.ron`). Without the files they speak our own lines over a walkie-talkie (WP11.2b). Which variant of a voice line you like
is a matter of ear: try them in the F1 *Sound browser* and change the name in `ra_mapping.ron`. Rules:
[`docs/rules/voices.md`](docs/rules/voices.md).

Missing, unreadable or unknown files are fine: those events keep their CC0
sound and the game prints one warning.

### Extracting the sounds and music to WAV (`sf_ra_extract`)

Instead of the `.mix` archives, Staalfront can also read a folder of WAV
files made from **your own** Red Alert disc by the `sf_ra_extract` tool. It
reads a CD image (`.iso`), a mounted disc or install directory, or one `.mix`
file, and writes every sound effect, voice and music track as 16-bit WAV.
Videos (`.vqa`) are skipped (only counted), including their sound. Zip files
are not read: unzip first. On Windows:

```
cargo run --release -p sf_ra_extract -- "C:\Downloads\RedAlert\CD1\redalert.iso" --out C:\Games\RedAlertSounds
cargo run --release -p sf_game -- --ra-audio C:\Games\RedAlertSounds
```

The WAVs land in `<out>\<archive>\<name>.wav` (nested archives as
subfolders). `--dry-run` only lists what would be written; the summary at the
end shows the archives found, sounds written, failed entries with the reason,
skipped videos and the total size. Run it once per CD image with the same
`--out` folder if you have both. The game looks a name up in the WAV folder
first and falls back to the CC0 sound as before; the F1 sound browser lists
the WAV folders too.

**File names.** MIX archives store only a hash of each file name, and
Staalfront ships no list of Red Alert file names, so without help the files
are called `#1A2B3C4D.wav` (the id the mapping file accepts as well). If you
have or make a list of file names (one per line, such as `CLICK.AUD`; for
example written down from the F1 sound browser while listening), pass it with
`--names names.txt` and those files get their name (`CLICK.wav`).

**Keep the output out of any repository.** The tool refuses an `--out` folder
inside a git checkout (a `.git` above it); extracted Red Alert audio may never
be committed, shared or uploaded (B11).

## Layout

`crates/` holds the libraries (`sf_math`, `sf_sim`, `sf_data`, `sf_ai`,
`sf_engine`, `sf_render`, `sf_ui`, `sf_audio`, `sf_cutscene`, `sf_net`) and
`sf_game` (the game shell as a library, plus the development viewer binary);
`tools/` holds `sf_editor`, `sf_headless`, `sf_demo` (the engine demo and
benchmark, the same shell with the demo's defaults), `sf_icon_gen` (writes the
placeholder strategic icons in `assets/icons`), `sf_music_gen` (verifies and lists our 9 original 44.1 kHz stereo Ogg Vorbis tracks in `assets/audio/music`: `cargo run -p sf_music_gen -- --check`, `-- --table`; composed offline in `tools/sf_music_gen/compose/` with FluidSynth, SciPy mastering, and MIT/CC0 MuseScore General & FluidR3 GM SoundFonts per `assets/LICENSES.md`), `sf_sound_gen` (writes the CC0 fight sounds in
`assets/audio/sfx`: `cargo run -p sf_sound_gen` to regenerate, `-- --check` to compare, `-- --table` to list them), `sf_voice_gen` (filters the committed Piper renders in `tools/sf_voice_gen/voice_src` into the CC0 unit voices in `assets/audio/voice`: `cargo run -p sf_voice_gen`, `-- --check`, `-- --table`) and `sf_asset_check` (checks
delivered `.glb` models against the art brief).
See PLAN.md section 1.1.
