# Test speed: design and build brief (onderzoeker, 17-12-2026)

Read-only research. Sources: `origin/join/look-v2` (2da56262), CI run 50167324037 (push to main, WP10.5a, both
systems; job logs 154705893802 win-game, 154705893727 linux-game, 154705894343 win-workspace, 154705893327
linux-workspace), `gh cache list`, laptop `~/.cargo/config.toml`, `sccache --show-stats`, and the Fable diagnosis
`sf-game-test-time.md` (same folder; its numbers checked against run 50167324037, they agree within ~10 %).
Nothing was built or run. Every "est." is an estimate; the measurements in section 6 decide.

## 1. Where the time goes (evidence)

Already done, do not propose again: dev `opt-level = 1` (WP0.9, #235, root Cargo.toml); sccache and `rust-lld`
on the laptop (`C:/Users/Tijmen!/.cargo/config.toml`, global, not in the repo). Linux rustc >= 1.90 links with
rust-lld by default already; Windows CI still uses MSVC `link.exe`.

Laptop, per WP:
- Cold build ~8.5 min although sccache hits 91.5 %: sccache cannot cache what dominates. Stats: non-cacheable
  `incremental` 142 (all workspace crates), `crate-type (bin)` 164 (every test harness and build script),
  `proc-macro` 56, `multiple input files` 237. So each new per-worktree target dir recompiles every sf_* crate,
  every build script, every proc macro, and links every test exe.
- `cargo test -p sf_game` 45-52 min: build ~8.5 + lib (884 tests, ~180 of them build a whole `Runner`) + 36 GPU
  binaries run strictly one after another on WARP (tests use `GpuOptions::software()` = `force_fallback: true`,
  `crates/sf_render/src/gpu.rs:158-167`; WARP always exists on Windows, so the GTX 1650 is never used).
- WARP fixed start-up cost ~14 s median per headless renderer (Fable, 57 renderers, up to 637 s); lavapipe 0.8 s.
  Probable part of it: wgpu's DX12 shader compiler default is FXC ("old, slow and unmaintained",
  docs.rs/wgpu-types/30.0.1 `Dx12Compiler`); sf_render does not call `with_env`, so `WGPU_DX12_COMPILER` is
  ignored (`gpu.rs` `Gpu::instance`). FXC runs on the CPU for hardware adapters too. Not verified.
- Integration-test executables: sf_headless 75, sf_game 53, sf_render 43, sf_sim 31, sf_model_gen 15, sf_data 14,
  sf_bridge 13, rest 27 (~271). sf_game/sf_render ones each link wgpu + the whole game and are recompiled and
  relinked after every edit of their crate. Full debuginfo (`[optimized + debuginfo]` in every log); a laptop
  target holds 175-574 MB of PDBs for 9-33 exes.
- sf_model_gen 9 min/run: five binaries each regenerate the model set; `tests/shade.rs` calls
  `sf_model_gen::set::all()` in three tests (lines 391, 460, 591) with no shared fixture; `generator.rs:575`
  shares one run per file through a `OnceLock` (its second run is the determinism check and must stay).
  CI Linux: shade 112 s, generator 95 s, models 86 s, decor 36 s, far_levels 36 s, run serially.

CI (run 50167324037):
| job | wall | compile | run | other |
|---|---|---|---|---|
| win workspace | 43.5 min | 17.5 min (no cache found) | ~12 min | demo smoke 7.3 min, release goldens 4.6 min |
| win game | 28.5 min | 10.8 min (no cache found) | lib 303 s + integration 10.5 min | cache save 1.6 min |
| linux workspace | 22.6 min | 9.2 min (cache "hit") | 8.7 min | smoke+release ~4 min |
| linux game | 11.8 min | 7.4 min (cache "hit") | lib 117 s + ~1.8 min | |

CI cache is broken in two ways:
1. Swatinem's key hashes `Cargo.lock`, member `Cargo.toml`s and `rust-toolchain.toml`, not the root
   `Cargo.toml` (log job 154705893727 lines 264-300). The Linux main caches (key `...-1da7d75f`, 15-12) predate
   WP0.9's profile change: "full match: true", then 215 `Compiling` lines (all deps rebuilt), and a full match is
   never re-saved. The cache is restored (450 MB) and useless on every run.
2. 60 caches, 11.1 GB > the 10 GB repo limit: every PR saves ~1.5 GB of its own, so main's Windows caches get
   evicted ("No cache found" on main for win game and win workspace).

## 2. Why the tests do not use the video card (owner's question)

Actual reason, from the code and its history: comparability, then a hang.
- WP1.4 (#6, 0ae43bce, 14-10-2026) made `GpuOptions::software()` prefer a software adapter "so results are
  comparable between machines" (`crates/sf_render/tests/screenshot.rs:4-6`). The 15 golden-image files in
  `crates/sf_render/tests/` compare with a tolerance tuned on two software rasterisers (12/255 per channel, 2 %
  of pixels, `screenshot.rs:17-26`); the sf_game screenshot tests use pixel-count thresholds measured on
  lavapipe/WARP ("No golden image (the two software drivers differ a little)", `damage_screenshot.rs:9-10`).
- #186 (8b0cc9c5, 02-12-2026): Vulkan hangs during adapter enumeration on the Optimus laptop, so tests are DX12
  only on Windows (`gpu.rs:135-147`); unrelated to software-vs-hardware.
- Precedent: `SF_HW_GPU=1` already exists for one file, `crates/sf_render/tests/terrain_photo.rs:423-436`, because
  WARP "does not finish on the reference laptop for any terrain test" (docs/conventions.md §10).

Assessment of a local opt-in `SF_TEST_GPU=hardware`:
- Where: inside `GpuOptions::software()` itself (all GPU tests must call it; `test_gpu_options_guard.rs`
  enforces that), so one change, no 70-file refactor. When `SF_TEST_GPU=hardware` and `CI` is unset it returns
  `test_hardware()`; when `CI` is set it ignores the variable and prints that it did. It panics when
  `SF_UPDATE_GOLDEN` is also set: goldens are made on software only.
- Saving, est.: draw time drops to near zero; start-up keeps whatever FXC costs. GPU phase of a full sf_game run
  ~17-25 min on the laptop -> est. 6-12 min. Per WP with test selection (section 4) only 1-5 GPU files run, so
  est. 2-6 min per look WP; large for batch runs and for terrain tests that never finish on WARP.
- Likely to differ on hardware: the sf_render golden files with MSAA, shadows, AO, alpha and blending
  (`msaa_gpu`, `sun_shadow_gpu`, `ao_gpu`, `foliage_gpu`, `smoke_gpu`, `grade_gpu`, `decal_gpu`, `surface_gpu`,
  `terrain_lod_screenshot`); sf_game measured-contrast tests (`terrain_readability`, `vehicle_trial_look`,
  `anim_trial_look`, `fog_screenshot`, `shadow_screenshot`, `effects_screenshot`). Causes: texture LOD and
  anisotropy, shadow compare and depth precision, blending rounding. Also a code-path difference: hardware has
  `TIMESTAMP_QUERY`, so `Gpu::timestamps` is true there (`gpu.rs:228-238`).
- VRAM: `HeadlessSlot` keeps one device per test process; two builders -> two devices. Est. 0.3-0.8 GB each at
  960x540 with set_v6 textures and shadow maps; fits in 4 GB (on Optimus the desktop is on the iGPU). Measure.
- Reporting: a GPU test that fails with `SF_TEST_GPU=hardware` is re-run alone without it (WARP) before anything
  else. Passes on WARP -> "hardware-only difference", listed in the PR body under its own heading, not a defect;
  no threshold, golden or assertion changes because of a hardware run. Fails on WARP too -> a defect. CI
  (lavapipe on every PR, WARP on every join/main push) stays the judge.
- The one measurement (laptop, second slot idle, same build): `cargo test -p sf_game --tests` and
  `cargo test -p sf_render --tests`, once plain and once with `SF_TEST_GPU=hardware` and `SF_GPU_TRACE=1`, with
  `nvidia-smi --query-gpu=memory.used --format=csv -l 1` logging. Record per-binary "finished in", failures,
  peak VRAM, and the gap from "device ready" to the first test output (start-up split).
- Recommendation: yes, as a local opt-in, built in PR 2, adopted in the builder rule only if the run shows
  >= 40 % less GPU time and at most 3 hardware-only failures (all named). If start-up stays >= 8 s per renderer on
  hardware, FXC is the cost and the DXC follow-up (section 7) becomes the next step.

## 3. Options weighed

| option | saving laptop / CI (est.) | effort | quality risk | verdict |
|---|---|---|---|---|
| A. Tier table + test picker, full suites in CI | 30-40 min per WP / 0 | M | misses caught by PR CI (Linux) and join-push CI (Windows) | PR 1 |
| B. Batching: no local full run; join-push Windows CI is the full Windows run | 45-50 min per WP / 0 | S (rule) | same as A | PR 1 (rule) |
| C. Persistent per-slot target dirs + mtime guard | 8.5 -> est. 2-4 min cold build per WP | S | stale build if the mtime guard is skipped; the script makes that impossible | PR 1 |
| D. `debug = "line-tables-only"`, deps `debug = false` | 1-3 min links, GBs of disk / 1-3 min per job | S | none for assertions; debugger loses locals | PR 2 |
| E. deps `opt-level = 2` in Cargo.toml (now only via laptop `--config`) | removes flag drift between builders / faster wgpu, ron, png in CI runs | S | none (no fast-math; release untouched) | PR 2 |
| F. CI cache key + save only on push | 0 / Linux 3 min, Windows 4-6 min per job | S | none | PR 2 |
| G. rust-lld for Windows CI | 0 / est. 2-4 min per Windows test job | S | low | PR 2 |
| H. CI `smoke` group split off `workspace` | 0 / Windows wall 43 -> ~30 min, Linux 22.6 -> ~18 | S | none; more runner minutes | PR 2 |
| I. `SF_TEST_GPU=hardware` opt-in | 2-6 min per look WP, 10+ min per full run | S | section 2 | PR 2 + measurement |
| J. Merge integration tests (sf_game, sf_render, sf_model_gen) into few binaries + shared model-set fixture | est. 3-6 min per cold sf_game build, sf_model_gen 9 -> ~4 min / 2-5 min per job | M | hidden global state; guarded by a reachability check | PR 3 |
| K. cargo-nextest as runner | GPU in parallel processes | M | breaks OnceLock fixtures (one process per test) | no (section 8) |

## 4. Chosen design, in order of saving per effort

1. PR 1 `wp/0.10-test-tiers` (A, B, C): local work runs only what the change can break; CI runs everything.
2. PR 2 `wp/0.11-build-and-ci-speed` (D, E, F, G, H, I): cheaper builds everywhere, working CI cache,
   hardware opt-in.
3. PR 3 `wp/0.12-test-binaries` (J): fewer, shared test executables in the three wgpu/model crates.
All three branch from `join/look-v2`, one at a time (PR 3 renames test targets that the PR 1 table lists).
No assertion, test, golden, `.expected` or pin changes in any of them.

## 5. Build steps per PR

### PR 1 - wp/0.10-test-tiers
Files: `scripts/test-tiers.tsv` (new), `scripts/pick_tests.py` (new), `scripts/tests/test_pick_tests.py` (new),
`scripts/cargo-slot.sh` (new), `.github/workflows/ci.yml` (lint job: one step), `.claude/agents/bouwer-sonnet.md`
and `.claude/agents/bouwer-opus-low.md` (item 10 and a "Local tests" section), `docs/conventions.md` §10
(one paragraph), `docs/progress.md` (WP0.10 note), PLAN.md §13 (one bullet).

1. `scripts/test-tiers.tsv`, tab separated, `#` comments, header `crate target tier flags`. One row per
   integration-test target in the workspace (all ~271). `tier`:
   - `gpu`: the target's sources contain `GpuOptions::software`, `GpuOptions::test_hardware`,
     `Renderer::headless` or `Gpu::headless`.
   - `long`: CPU only, >= 20 s "finished in" on Windows CI (take them from run 50167324037 jobs listed at the
     top; e.g. sf_headless `save_economy`, `save_game`; sf_model_gen `generator`, `shade`, `models`, `decor`,
     `far_levels`; check `ai_perf`, `match_m1`, `sim_crowd`, `pinned`).
   - `fast`: the rest.
   `flags`: `timing` when the sources call `.elapsed()` and assert on it (e.g. sf_game `sim_thread`,
   `replay_exact`, `props_view`, `harvest_minimap_cost`, `sidebar_cost`; sf_headless `ai_perf`, `*_perf`),
   else `-`.
2. `scripts/pick_tests.py` (stdlib only, run with `python -I`):
   - `--check`: from `cargo metadata --format-version 1 --no-deps`, every `test` target of every workspace
     package appears exactly once in the table and every row names an existing target; the `gpu` rule above
     holds both ways (source scan of the target file and, after PR 3, every `.rs` under its directory); a
     `timing` flag is present iff the sources contain `.elapsed()`. Exit 1 with the list of offenders.
     After PR 3 it also checks that every `tests/**/*.rs` file is reachable (a `[[test]] path`, or a `mod`
     line in a reachable file) - with `autotests = false` an unlisted file would otherwise never run.
   - default mode: `--base` (default `origin/join/look-v2`; use the PR's base). Changed paths = `git diff
     --name-only $(git merge-base HEAD BASE)` + uncommitted + untracked (`git ls-files -o --exclude-standard`).
     Touched crates T: path under a package dir (from metadata). Root `Cargo.toml`, `Cargo.lock`,
     `rust-toolchain.toml`, `.cargo/**`: T = all packages. `assets/**`: T = every package whose sources contain
     the string `assets` (precomputed by scanning; print the list). `docs/**`, `*.md`, `.claude/**`,
     `.github/**`, `scripts/**` (other than tiers/picker): no crate. Any other path: T = all packages, with a
     warning "unmapped path". R = workspace packages that depend on T, transitively, normal or dev deps.
   - Selection: for every package in T u R: `--lib` (if it has one), `--bins` (if any), every `fast` target.
     For T only: `--doc` as a separate command. Any target of any tier whose own source file changed or was
     added. Every target named with `--also <crate>/<target>` (the brief names the GPU/long tests of a look WP).
   - Output: one `cargo test --no-fail-fast -p <crate> ...` line per crate; then `SKIPPED (CI runs them):` with
     every unselected target and its tier; then `selected X of Y targets`. `--run` executes the lines through
     `scripts/cargo-slot.sh` and prints the summary. Never selects nothing silently: with no crate touched it
     prints "no Rust change: nothing to test" and the full SKIPPED list.
3. `scripts/tests/test_pick_tests.py` (unittest, fake metadata JSON and diffs): docs-only change -> no
   command; `crates/sf_sim/src/x.rs` -> sf_sim, sf_headless, sf_game fast tiers and libs; a changed gpu test file
   is selected; an unmapped path selects all; `--check` fails on a missing row, an extra row, a gpu file tagged
   fast, an unreachable test file.
4. `scripts/cargo-slot.sh <slot> <cargo args...>`: `CARGO_TARGET_DIR=C:/sf-target/<slot>` (override with
   `SF_TARGET_ROOT`). If `$CARGO_TARGET_DIR/.sf-worktree` differs from `git rev-parse --show-toplevel`, run
   `git ls-files -z | xargs -0 touch` in the worktree, then write the marker; then `exec cargo "$@"`. Reason:
   cargo decides freshness of workspace crates by mtime, so a worktree whose files are older than the slot's
   last build would otherwise test stale code; touching forces a rebuild, and incremental compilation keeps it
   cheap (cargo passes workspace paths relative to the root, so `-C metadata` and the incremental caches match
   across worktrees - est., measured in M2). Print the slot and whether it touched.
5. CI lint job (Linux and Windows both run lint on push): step `python -I scripts/pick_tests.py --check` and
   `python -I -m unittest discover -s scripts/tests -v`, after the existing setup-python step.
6. Agent files and conventions: the rule of section 9, verbatim.

### PR 2 - wp/0.11-build-and-ci-speed
Files: root `Cargo.toml`, `.github/workflows/ci.yml`, `crates/sf_render/src/gpu.rs`, `docs/conventions.md` §10,
PLAN.md §13 bullet, `docs/progress.md`, the agent files (drop the `--config` flags from their test commands),
`scripts/test-tiers.tsv` if the CI groups change names nothing there.

1. Root `Cargo.toml`: under `[profile.dev]` add `debug = "line-tables-only"`; add
   `[profile.dev.package."*"]` with `opt-level = 2` and `debug = false`. Keep the existing per-package
   `opt-level = 3` blocks (more specific wins). Comment with the measured numbers. Before: grep that no test
   inspects backtraces (`Backtrace|RUST_BACKTRACE` in crates/ tools/: none found on 2da56262).
2. `ci.yml`, every `Swatinem/rust-cache@v2`: `key: <existing or job name>-${{ hashFiles('Cargo.toml',
   '.cargo/config.toml') }}` and `save-if: ${{ github.event_name == 'push' }}` (PRs restore their base
   branch's cache and save none). Optionally bump `prefix-key: v1-rust` once to drop the stale ones.
3. `ci.yml`: for `runner.os == 'Windows'` set `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER: rust-lld.exe` (job
   env via an expression, or a step writing to `$GITHUB_ENV`). If the minimal toolchain profile lacks it on the
   runner, the first Windows run fails at link: then drop this item and note it.
4. `ci.yml`: new test group `smoke` (both OS, same matrix rule) that runs the demo and sandbox smoke steps, the
   upload, and the three release golden steps, moved unchanged from `workspace` (their `if:` becomes
   `matrix.group == 'smoke'`). Update the group comment. Every step still runs exactly once per OS.
5. `gpu.rs` `GpuOptions::software()`: the `SF_TEST_GPU=hardware` switch of section 2 (ignored with a printed line
   when `CI` is set; panic when `SF_UPDATE_GOLDEN` is set too). Unit tests in `gpu.rs` for the decision function
   (take the three env values as arguments; do not set env vars - `unsafe` is forbidden). docs/conventions.md §10:
   one paragraph next to `SF_HW_GPU`.
6. Run the section-2 measurement on the laptop and put the table in the PR body.

### PR 3 - wp/0.12-test-binaries
Files: `crates/sf_game/Cargo.toml`, `crates/sf_render/Cargo.toml`, `tools/sf_model_gen/Cargo.toml`, moves under
their `tests/`, `scripts/test-tiers.tsv`, docs that name moved targets (grep `--test <name>` in docs/, PLAN.md,
.claude/, scripts/, ci.yml), `docs/progress.md`.

1. Per crate `autotests = false` in `[package]` and explicit `[[test]]` entries:
   - sf_game: `gpu` (`tests/gpu/main.rs`, all gpu-tier files), `logic` (`tests/logic/main.rs`, the other
     files), and a standalone `[[test]]` for each file that (a) has the `timing` flag, (b) declares a
     process-wide `static` that tests write (`sim_thread.rs:29` `ONE_AT_A_TIME`), (c) has `fn main` or
     `harness = false`, or (d) starts threads with a set stack size for a stack guard.
   - sf_render: `gpu` and `cpu` the same way; standalone for timing files (`texture_cost`, `icons_screenshot`,
     `shadow_screenshot`, `skinning`, `painted_vehicle_pictures` if their `.elapsed()` is asserted).
     `test_gpu_options_guard.rs` scans `tests/` - confirm `rust_files` recurses into the new subdirectories.
   - sf_model_gen: one `main` binary; add `tests/main/fixtures.rs` with
     `pub fn model_set() -> &'static [..]` (a `OnceLock` over `sf_model_gen::set::all()`) and use it in the
     three `shade.rs` calls and any other `set::all()` call in the moved files that only reads it. Do not route
     `generator.rs`'s two runs through it (its second run is the determinism check).
2. Moves with `git mv tests/x.rs tests/<bin>/x.rs`; `main.rs` = `mod x;` lines only. Allowed edits inside moved
   files: `use` paths, `mod common` -> `super::common`, `#![...]` inner attributes kept or moved to main.rs.
   Nothing else (no assertion, constant or test-name change).
3. Update the tier table (targets are now `gpu`, `logic`, `main`, the standalones) and `pick_tests.py --check`
   must pass, including the reachability check.

## 6. Invariants and how each PR proves them

- Same tests, per crate. Before (on the PR's base) and after, for each changed crate C:
  `for t in <every test target of C>; do cargo test -p C --test $t -- --list --format terse 2>/dev/null |
  sed -n "s/: test$//p" | sed "s|^|$t::|"; done | sort > before.txt`; after, the same loop over the new
  targets, without the prefix for merged binaries (their names already read `<old file>::<test>`). `diff` must be
  empty. Same with `-- --list --ignored`. Lib and doc counts: `cargo test -p C --lib -- --list --format terse |
  grep -c ': test$'` equal. PR 1 and 2 change no test target, so the check there is only the CI totals.
- CI totals: the sum of `N passed; M ignored` over every `test result:` line per group and OS, before (run
  50167324037) and after, equal (PR 3: per crate the same; PR 2: the `smoke` lines move groups, nothing lost).
- Pins byte-identical: `git diff --name-only origin/join/look-v2...HEAD -- '*.expected' '**/golden/**'
  '**/golden.rs' 'tools/sf_headless/tests/pinned.rs' 'assets/'` is empty. PR 2 additionally runs
  `cargo test -p sf_sim --test golden`, `cargo test -p sf_math --test golden`, `cargo test -p sf_data --test
  golden`, `cargo test -p sf_headless --test pinned` after the profile change and quotes the results.
- PR 3 moves are pure: `git diff -M origin/join/look-v2...HEAD -- <crate>/tests | grep '^[-+][^-+]'` shows only
  `mod`, `use`, `#!`-attribute and `[[test]]`-related lines; paste the count.
- CI still runs everything on both systems: every test target appears in exactly one group per OS (unchanged
  `cargo test -p` / `--workspace --exclude` commands pick up the new targets; the headless-rest loop is
  untouched because sf_headless is not merged).
- `pick_tests.py --check` green in CI lint.

Measurements (laptop, note whether the other slot was busy; CI from the run of the PR's merge push):
| id | what | before | target |
|---|---|---|---|
| M1 | cold `cargo test -p sf_game --no-run` (fresh target) | ~8.5 min | <= 7 min after PR 2 |
| M2 | same in a slot dir used by the previous package (`cargo-slot.sh`) | ~8.5 min | <= 3.5 min |
| M3 | full `cargo test -p sf_game` | 45-52 min | <= 30 min (PR 2+3), <= 22 min with hardware opt-in |
| M4 | `pick_tests.py --run` on a typical look WP (replay join J3c's diff) | 45-52 min | <= 15 min incl. build |
| M5 | `cargo test -p sf_model_gen` | 9 min | <= 4 min (PR 3) |
| M6 | CI Windows wall on a push (main/join) | 43.5 min | <= 30 min |
| M7 | CI Linux PR wall | 22.6 min | <= 17 min |
| M8 | CI deps rebuilt on a cache hit (`Compiling` lines of non-sf crates) | 200+ | 0 |

## 7. Follow-ups, not in these PRs

- DXC instead of FXC on Windows (`Dx12Compiler::DynamicDxc` needs `dxcompiler.dll` >= 1.8.2502 next to the
  exe; `StaticDxc` needs the `static-dxc` feature). Also speeds the game's start on the laptop. Owner decision
  (new binary dependency, Windows pixels may move within tolerance). Decide after the PR 2 measurement.
- Runner fixture for the ~180 sf_game lib tests that build a whole `Runner` (load icons, cursor art, bindings,
  map once per process; share immutable data only). Needs per-test seconds first: one local
  `cargo nextest run -p sf_game --lib` as a measuring instrument (install once, not adopted).
- Merge sf_headless and sf_sim test binaries: only if PR 3 shows link time per exe matters without wgpu.

## 8. What not to do, and why

- cargo-nextest as the runner: one process per test defeats the `OnceLock` fixtures (`generator.rs:575`,
  `formation_base.rs:437`, `models.rs:16-22`, 21 `static LOOK` caches in sf_game src) and the PR 3 model-set
  fixture; doc-tests need a second runner; its gain is parallel WARP processes, which on 6 cores shared by two
  builders is small. Use it once to measure, not to run.
- Lower resolutions, fewer ticks, `#[ignore]` on slow tests, retries: weaken or hide assertions.
- One renderer shared and reset across tests: state leaks between tests can hide failures.
- One target dir shared by both builders at once: cargo's build lock serialises them, and the mtime problem of
  section 5 PR 1 step 4 gets worse. One dir per slot, never shared concurrently.
- `--release` for test runs: overflow checks and debug assertions go off.
- `CARGO_INCREMENTAL=0` locally, or expecting sccache to cache workspace crates: incremental is what makes the
  slot dirs pay; sccache never caches incremental units.
- Running the full sf_game suite locally per WP "to be safe": Windows CI on the join push runs the same WARP
  suite.

## 9. The new local rule for builders (paste into both builder agent files, item 10)

Run every cargo command as `scripts/cargo-slot.sh <slot> ...` with the slot the brief gives (a or b), `-j 2`,
no `--config` flags. Per WP: `cargo fmt -p <touched crates> -- --check`, `cargo clippy -p <touched crates and
their reverse deps> --all-targets -- -D warnings`, then `python -I scripts/pick_tests.py --base <PR base> --run`
plus `--also <crate>/<target>` for every GPU or long test the brief names or the WP's look depends on. Paste the
picker's selected and SKIPPED lists in the PR body. Never run `cargo test --workspace`, a whole crate's GPU or
long tier, or sf_headless `save_economy`/`save_game`, unless the brief asks: CI runs them on every PR (Linux) and
every join/main push (Linux and Windows), and the orchestrator checks those runs in batch. If
`SF_TEST_GPU=hardware` was adopted (PR 2), use it for the GPU tests you run; a GPU failure there is re-run alone
without it before it counts, and a hardware-only failure is listed in the PR body as such, never "fixed" by
changing a threshold, golden or assertion. A failure in a `timing`-flagged test on a busy laptop is re-run alone
once before it counts. A change to `sf_sim`, `sf_math`, `sf_bridge` or scenario data also runs the release
scenarios the brief names with `--expect`.

## 10. Needs the owner

1. The rule change itself: builders stop showing a full local `cargo test` green; CI (not the laptop) is the
   full-suite judge, merge to main only with a green join-head push run on both systems.
2. Bitdefender: excluding `C:/sf-target/`, `~/.cargo` and the sccache dir from on-access scanning would cut the
   first-run scan of every new test exe (gain not measured). Security trade-off: owner's call.
3. Adopting `SF_TEST_GPU=hardware` for builders after the PR 2 measurement.
4. CI minutes: the `smoke` split adds one job per OS per run (more runner minutes, shorter wall time).
5. DXC follow-up (section 7).
