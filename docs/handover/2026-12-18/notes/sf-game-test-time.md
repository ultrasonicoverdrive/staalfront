# sf_game test time: where it goes and what cuts it

Read-only diagnosis, 17-12-2026. Source: `origin/join/look-v2` (git show/grep) and CI run
50157041182 (push to join/look-v2, commit "join J3b"), jobs `test (windows-latest, game)` and
`test (ubuntu-latest, game)`. Nothing was built or run locally. Every "est." below is an estimate
from CI numbers, not a local measurement.

## 1. What the suite is

- 1102 tests (14 ignored) in 56 executables: the lib (884 tests), `main.rs` (0), 54 integration
  files in `crates/sf_game/tests/*.rs` (218 tests), doc-tests (0).
- 31 integration files create a headless renderer; each has its own copy of a `renderer()` helper
  (`Renderer::headless(W, H, &GpuOptions::software())`, hardware only as fallback when no software
  adapter exists). 57 renderers are created per run. Most use 960x540.
- No shared `tests/common` module, no once-per-process renderer or asset fixture in the tests.
- Lib: only 3 files touch the GPU; about 180 tests under `src/runner/*_tests.rs` + `runner.rs`
  each build a whole `Runner` (`save_tests.rs:61 try_runner` -> `make_map` + `Runner::with_sim`:
  map, world, sim thread, icons, HUD, cursor art, bindings read from disk).

## 2. CI timing (run 50157041182)

| | Windows (WARP, DX12) | Linux (lavapipe) |
|---|---|---|
| whole job | 35.5 min | 16.1 min |
| build until "Finished" (cache hit) | 6 min 33 s | 5 min 27 s |
| of which after "Compiling sf_game" (lib, lib-test, 55 links) | about 295 s | not split out |
| run, sum of "finished in" | 1664 s (27.7 min) | 576 s (9.6 min) |
| lib (884 tests) | 582 s | 313 s |
| 36 GPU integration binaries | 1041 s | about 236 s |
| other integration binaries | 41 s | about 27 s |

Windows is the proxy for the laptop: `GpuOptions::software()` sets `force_fallback: true`, and
on Windows WARP always exists, so the laptop's tests render on the CPU too. The GTX 1650 is not
used by any test (`crates/sf_render/src/gpu.rs:158-180`). Not verified on the laptop itself.

Top 15 on Windows (seconds, tests): lib 582.5 (884); fog_screenshot 137.6 (4);
damage_screenshot 106.8 (2); rifleman_screenshot 93.8 (5); props_screenshot 68.1 (3);
effects_screenshot 55.7 (3); faction_models_screenshot 53.3 (3); defences_screenshot 53.1 (3);
ai_screenshot 39.1 (2); build_screenshot 37.9 (3); sidebar_screenshot 31.5 (2);
repair_screenshot 31.4 (2); harvest_screenshot 30.9 (2); production_screenshot 29.2 (3);
power_screenshot 29.1 (2). Then force_fire_screenshot 23.9, match_screenshot 21.1,
shadow_screenshot 21.0, destruction_screenshot 19.9, barrel_pitch_screenshot 18.6.

Top on Linux: lib 312.9; fog_screenshot 24.8; damage_screenshot 23.3; rifleman_screenshot 21.2;
sim_thread 16.3; props_view 15.4. (Below the top five my name attribution in the Linux log was
unreliable; the seconds are right, the names less so.)

Two findings carry most of the time:

1. **A fixed cost of about 14 s per headless renderer on WARP.** After every `adapter:` line in
   the Windows log the next output comes a median 14.2 s later (p75 16.6 s, sum 637 s over 57
   renderers); on lavapipe the median is 0.8 s (sum 78 s). So up to 38 % of the Windows run is
   renderer start-up, not the test's own work. The 637 s is an upper bound: the gap also holds
   whatever the test did before its first print. What inside start-up costs it (pipeline and shader
   compile, terrain build, icon atlas) is not verified.
2. **The lib's 582 s is almost all the runner tests.** 485 of 884 tests are done after 10 s;
   then `runner::*` tests finish one at a time, 4 to 20 s apart, until 555 s; the last 300 tests
   (alphabetically after `runner`) finish within a second of each other. Two runner tests ran over
   60 s. Each runner test builds a full `Runner`; I found no lock that serialises them, so this is
   CPU load on a 4-core runner, not waiting.

Local 45-52 min against 34 min for the same step on Windows CI: `-j 2` slows only the build and
the 55 links, and the laptop is shared with a second builder. Not measured.

## 3. Parallelism today (question a)

- Cargo runs the 56 executables one after another.
- Inside one executable libtest uses one thread per logical core. Nothing sets
  `--test-threads` or `RUST_TEST_THREADS` (ci.yml, agent files, `.cargo/` absent). `-j 2` limits
  compile jobs only, not test threads.
- GPU tests: `HeadlessSlot` (`crates/sf_render/src/gpu.rs:260-320`) allows one headless renderer
  per process, held until the renderer drops. Reason: WARP crashed when several devices were
  made at once in one process (PR #18). Because executables are also serial, at most one GPU
  test runs at any moment in the whole run. The GPU phase (17 min on Windows CI) is fully serial.
- The lib phase is already parallel and CPU-bound.

What more at once would gain on 6 cores, 16 GB, two builders:
- Lib phase: nothing; it already uses every core. Two builders testing at once halve each other.
- GPU phase: 2 or 3 GPU test processes side by side (the slot is per process, so separate
  processes are allowed) could cut 17 min to perhaps 7-10 min when one builder tests alone.
  Unverified: WARP is itself multi-threaded, so the gain may be well under linear, and I do not
  know the memory per WARP process. Cap at 2-3 until measured.
- The GTX 1650 gains nothing today, because no test uses it.

## 4. Options

| # | Option | Est. saving | Effort | Risk |
|---|---|---|---|---|
| 1 | Run per WP only the touched tests via a small script (changed paths -> `--lib <module>::` filters and `--test` names); full suite stays in CI | 45 min -> 5-15 min per WP | S | Low; a miss is caught by PR CI (Linux) and by Windows CI on the push to join/** |
| 2 | Batch the full local run: once per integration merge, not per WP (question b) | (N-1) x 45 min per batch of N | S | Low; a failure must be traced to a WP, but PR CI already ran each WP on Linux |
| 3 | cargo-nextest with a `gpu` test group (max 2-3 at once) and per-test timings | run phase 28 -> est. 15-18 min alone | S | Medium-low; memory and WARP behaviour with several processes unverified; 884 lib tests become 884 processes (est. +1 min on Windows) |
| 4 | `[profile.dev] debug = "line-tables-only"` (and `debug = false` for dependencies) | est. 1-3 min of link time per run, smaller target dirs | S | Low; backtraces keep file and line; debugger loses variables. Size of gain unverified |
| 5 | Merge the 54 integration files into 2-3 binaries (`look`, `logic`) as modules | est. 4-8 min of linking locally per run; makes option 1 a one-liner (`--test logic`) | M | Low; mechanical. GPU tests stay serial inside the binary, as they are across binaries now |
| 6 | Runner fixture in the lib tests: load the immutable inputs (icons, cursor art, bindings, the parsed map per command line) once per process and clone | est. 3-6 min of the lib's 9.7 min | M | Low if only immutable data are shared; needs per-test timings first (option 3 gives them) |
| 7 | Local opt-in to the hardware adapter (`SF_TEST_GPU=hardware`), through one shared helper instead of 31 copies; CI stays on software | up to est. 10 min of the 17 min GPU phase | M | Medium; pixel thresholds are tuned on WARP/lavapipe and may fail falsely on the GTX 1650; DX12 device start time on Optimus unknown |
| 8 | One renderer per test binary, reset between tests | est. 6 min now; up to 13 min combined with option 5 | L | Medium-high; state leaking between tests can hide or cause failures |

Not recommended: lower resolution or tick counts. The assertions count pixels at 960x540 and
check states reached after set ticks, so changing them means re-pinning thresholds, and the
fixed start-up cost, not the frame count, is the larger part.

### Question b: batching

It helps, and it costs little, because the local full run duplicates CI: every PR runs the whole
sf_game suite on Linux (16 min), and every push to `join/**` or main runs it on Windows with the
same WARP adapter the laptop uses. Per WP a builder would run fmt, clippy, the lib modules and
test files it touched (option 1), and for shared look data the look group. The full local run
then happens once on the integration branch after merging several WPs, or not at all when
Windows CI on that push is green.

## 5. Recommended order

1. Options 1 and 2 now: no code risk, largest saving.
2. Option 3 once the laptop is free: one run gives the per-test seconds that sections 2 and 4
   lack, and decides between options 6, 7 and 8.
3. Options 4 and 5 together in one small WP.

## 6. Not verified

- Any timing on the laptop; the 45-52 min split between build, link and run.
- What the 14 s WARP start-up consists of.
- Per-test seconds in the lib (the log has finish order only, because of `--nocapture`).
- Memory per WARP test process; whether several WARP processes at once are stable.
- That the laptop picks WARP (read from the code, not observed).
- Link time per test executable locally.
