# Build plan WP0.114e: runner tests, decode the models once per program

Read at `origin/main` ba7de46f. Logs: run 51221704700 (newest finished green `main` run), jobs 158213142181 (Linux) and 158213142053 (Windows). Nothing built or run. #298 (WP0.114b) was not on `origin/main` when read, so I did not see its code.

## Goal
`game-lib-runner` test step from 512 s (Linux) and 541 s (Windows) to at most 150 s on both; one trivial runner test alone from about 11 s to at most 3 s locally. Both numbers are estimates until step 0.

## Facts
- **The group is 164 tests, 162 run, 2 ignored.** It runs in parallel in CI: nothing sets `--test-threads` (`.github/workflows/ci.yml:141-144`, comment 125-130). Linux: build 1 min 51 s, tests 512.64 s. Windows: build 3 min 03 s, tests 541.49 s.
- **The renderer is not the cost.** One test of the 162 makes a renderer (`crates/sf_game/src/runner/scene_look_tests.rs:10`, 64 x 64). The logs have no `adapter:` line. `Runner::build` makes no renderer; that is `on_start` (`crates/sf_game/src/runner.rs:3868-3930`), which the tests do not call. Nothing to gain from a smaller look.
- **What a test runner does** (`try_runner`, `runner/save_tests.rs:61-77`; `runner.rs:5774`): `make_map` (591), then `Runner::build` (648): `make_world` (663), `Style::embedded`, `load_icons` (665, 5226: reads and decodes `assets/icons` each time), the scene (668-675), sim thread spawn (722-729), instancer, `TerrainGround`, `Hud::new`, cursor art, bindings from disk (about 809-830), audio config embedded only (no device).
- **Every scene calls `load_defs` and `load_roster`** (4852-4854, 4898-4929, 5023-5037). `load_roster` (4786) runs `Roster::build` with models on by default (`args.rs:265`). The loader decodes every glTF file once per build (`roster.rs:256-262`) through `load_pack_model` (`crates/sf_render/src/glb.rs:2477`), which also parses `models.ron` again for every model and decodes the PNGs (`glb.rs:599-703`). The config names 45 `set_v6` and 35 `set_v5` files, plus damage and build-stage files; `assets/set_v6` is 60.6 MB of glb and 22.7 MB of PNG.
- **Scene builds per run** (log line counts, same on both systems): 228 match starts, 43 loads, 55 sandboxes, 54 generated maps, 40 replays; about 330 runners for 162 tests. A restart or load in a test goes through `Runner::with_sim` again (`runner.rs:1137-1147`).
- **Where the seconds sit.** Linux log: `map: generated` at 01:50:04.1, `sandbox: ... placed` at 01:50:12.1, the test `ok` at 01:50:12.3. So world, icons, definitions and roster take about 8 s under four-thread load; everything after (sim thread, instancer, HUD, the test body) 0.2 s. 512 s x 4 cores / 330 builds is about 6 core-seconds per build. Generated maps: 0.7 to 0.86 s each (printed).
- **Ticks and waits are not the cost.** Saves take 0.1 ms on the sim thread; sleeps are 1 to 2 ms polls with long deadlines that are not reached (`save_tests.rs:108`, `quick_save_tests.rs:70`). The longest tests are the ones with several runners (`a_restart_keeps_the_scene_and_the_match_file` 26 s gap, the trigger mission 18 s). Cutting ticks would prove less and gain little; not proposed.
- **PR C of the 0.114 plan** (section 7.4): step 0 laps under `SF_GPU_TRACE` and the start order are done (#293, `docs/progress.md` "WP0.114c note"). Not done, by measurement: one shader module per source (3 ms a call) and the sample count into `build`. The planned old-order against new-order picture test: not checked. Follow-up 9 of that plan ("runner fixture") is this WP.

## Decision
A process-wide cache of decoded model files in `sf_render::glb`: plain CPU data, `OnceLock<Mutex<BTreeMap<Key, Arc<OnceLock<Arc<LoadedModel>>>>>>`. No renderer, no device, no GPU object. The key is the path, the axis convention, and length plus modified time of the glb and of every image file it names by URI; on a hit the files are checked again, so a changed file decodes again. Errors are not cached. The cache holds the model before `fit`; scaling stays per use. It is on in the game too, not `cfg(test)`, so tests and game run the same code. No test changes its runner, line, tick count or assertion.

## Steps, by gain per hour
1. **Laps (1 h, no gain itself).** Under an env variable, in `sf_game` only: print milliseconds for `make_map`, `make_world`, `load_icons`, `load_defs`, `Roster::build` (decode separate from the rest), sim spawn, and the part after. Run one `--sandbox` and one `--match m1` test alone; table in the PR body. If decode is under half, stop and report: the plan changes.
2. **Model cache (3 h; est. 512 s to 110-170 s in CI, 11 s to 2-3 s per test locally).** As decided above. `load_pack_model` takes the cached model. Parse `models.ron` once per `Loader`, not per model.
3. **Icons once (1 h; est. 5 to 20 s of CI wall, by the laps).** Same cache shape for `IconAtlas::load`, keyed by directory listing with length and time.
4. **Generated map once (1 h; est. 10 s of CI wall, 0.8 s per sandbox test).** `generate_cells(w, h, seed)` behind a map keyed by its three arguments, a clone handed out; only if `Map` is `Clone` and the laps show it still counts.
5. Not in this PR: sharing a whole `Roster` behind an `Arc` (`looks.rs:86` owns it in a `Box`); only if step 2 leaves the build of the roster itself large.

Total 6 hours plus measuring.

## Tests and mutations
New tests in `sf_render`:
- a cached load equals an uncached `load_glb` of the same bytes (`LoadedModel` is `PartialEq`);
- a file overwritten in a temp directory loads as the new model;
- a file that failed and then appears loads;
- two threads asking for one file get the same `Arc`, and a decode counter says 1.

New test in `sf_game`: a second `Roster::build` decodes 0 files (pins the gain).

Mutations that must fail a named test:
- key without the path: `anim_tests::the_vehicle_trial_draws_the_heavy_tank_with_the_textured_model`;
- no re-check of the files: the overwrite test;
- errors cached: the appears-later test;
- cache before the axis convention is in the key: the equality test with two conventions;
- cache after `fit`: an existing footprint test of the roster (name it in the PR).

Must not move: test names and count (`--list --format terse` before and after), goldens, `.expected`, `assets/**`, `sf_sim`.

## Measuring
Before and after, same machine: the laps of step 1; `finished in` of the whole group; three single tests with `--exact`; then `scripts/ci_times.py` on the PR's `game-lib-runner` log against run 51221704700.

## Commands
```
python -I scripts/cargo_slot.py a test -j 2 -p sf_game --lib -- runner:: --list --format terse
python -I scripts/cargo_slot.py a test -j 2 -p sf_game --lib -- --exact runner::anim_tests::the_default_game_does_no_animation_work --nocapture
python -I scripts/cargo_slot.py a test -j 2 -p sf_game --lib -- runner::
python -I scripts/cargo_slot.py a test -j 2 -p sf_render --lib -- glb::
python -I scripts/cargo_slot.py a clippy -j 2 -p sf_render -p sf_game --all-targets -- -D warnings
python -I scripts/pick_tests.py --base origin/main --run --slot a
```

## Parallel, and a second CI job
CI is parallel on four cores and CPU-bound; files are per test (temp directories carry the process id and a name), the one renderer test waits on the device slot only. A single-threaded local run is a choice of the caller, not of the repo. Two jobs would give about 260 s of tests each plus a second build (2 to 3 min): about 4 min of wall for double the runner minutes. Not worth it once step 2 lands; do not split.

## The real game
The first start gains nothing. Every restart, new match from the menu, load and replay builds a new `Runner` (`runner.rs:1137`) and decodes all models again; with the cache that wait goes. What is shown and simulated does not change.

## Risks
- Memory: the decoded set stays alive for the whole program. The textures are already `Arc`; in tests the peak should fall (four copies today).
- A file changed within the time resolution of the file system with the same length would be missed; the overwrite test must write a different length, and the PR says so.
- If cloning meshes out of the cache is itself slow, the gain is smaller; the laps show it.

## Not verified
- The split inside the 8 s (decode against world, icons, definitions): from code and two log stamps only.
- Texture sizes and the memory of the cache.
- The local 11 s and 590 s: taken from the brief.
- Whether `Map` is `Clone`, and the cost of `IconAtlas::load`.
- Per-test seconds: the logs give end times of parallel tests, not durations.

WP number: **WP0.114e**, branch `wp/0.114e-runner-model-cache` (0.114 A to d are taken; no 0.114e in `PLAN.md` or `docs/progress.md`).
