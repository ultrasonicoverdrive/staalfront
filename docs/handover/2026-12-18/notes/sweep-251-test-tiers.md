# Sweep PR #251 wp/0.10-test-tiers (head c7a92beb, base join/look-v2), 18-12-2026

Read-only. Sources read with `git show origin/wp/0.10-test-tiers:...`; no checkout, no cargo.
One experiment run outside the repo (scratchpad): how Python passes `--config` arguments to Git bash on Windows.
Not run: the picker itself on the real repo (it needs `cargo metadata`); every selection statement below is
derived from reading `scripts/pick_tests.py`, not from a run.

Verdict: FIX FIRST (defects 1-4), then safe as the rule. Nothing found weakens CI; all holes are local-only
skips that CI still catches, but two of them make the picker say "nothing to test" for a change that a fast,
cheap test pins, and one makes the documented command fail on the laptop.

## Defects (concrete)

### D1. The documented `--run --config 'profile.dev.package."*".opt-level=2'` breaks on Windows
`scripts/pick_tests.py:518-520` passes the cargo arguments as a list to `bash.exe`. Python escapes the inner
double quotes as `\"`, and the MSYS argument parser then merges everything after it into one argument.
Measured here with `C:\Program Files\Git\bin\bash.exe` and the PR body's exact flags:
bash receives `[test] [--config] [profile.dev.package.\*".opt-level=2 --config profile.dev.opt-level=1 -p sf_x]`.
So cargo gets a broken config value and loses `-p`. It fails loudly, not silently, but the command in the PR
body and in both agent files ("--config <each flag>") cannot work as written on the builders' machine.
The builder's end-to-end proof (`--run --slot a --paths tools/sf_fx_gen/src/lib.rs`) used no `--config`.
Smallest fix: write the flag with a TOML single-quoted key, `profile.dev.package.'*'.opt-level=2` (measured:
arrives intact as `profile.dev.package.*.opt-level=2`?? NO: see note) -- better fix: do not go through bash for
the arguments. Let `cargo-slot.sh` only do the guard (or port the 15 lines of guard to Python) and start cargo
from Python with `env CARGO_TARGET_DIR`, or pass the flags through an environment variable.
Note on the single-quote variant: bash strips nothing here (no shell parsing of argv), but the MSYS runtime
removed the single quotes: the argument arrived as `profile.dev.package.*.opt-level=2`, which is a different
TOML key (bare `*` is not a valid bare key). So quoting tricks do not solve it; avoid bash for argv.

### D2. `content/missions/*.md` change -> "no Rust change: nothing to test", but sf_data `buildings` reads them
`pick_tests.py:329-334`: a `.md` path touches no crate; `names_changed_file` (398-404) matches only the literal
last two path parts. `crates/sf_data/tests/buildings.rs:885` builds the path with
`format!("content/missions/{mission}.md")`, so `missions/F1-M03.md` is never found. 22 files. (`content/units.md`
is matched: named literally at buildings.rs:216 and units.rs:215.) Other directory reads of the same kind that
happen to be safe today: `content/briefings/*.fountain` (not `.md`, so "unmapped path" -> every crate).
Smallest fix: treat `content/**` like an unmapped path (every crate's fast tier), or match the parent directory
(`content/missions`) as well as the last two parts.

### D3. Changed non-Rust file inside a package never selects the target that reads it
`pick_tests.py:352` (`outside` = only paths outside every package) feeds `names_changed_file`. For a path inside
a package only "its sources changed" (`.rs` via `mod`) applies. So:
- `crates/sf_render/tests/golden/*.png` (27 files) changed: sf_render lib + fast run, the gpu target that
  compares that golden (e.g. `decal_gpu.rs:346` names `golden/decals_256.png`) is SKIPPED.
- `tools/sf_headless/tests/fixtures/ai_raid_970_v6.sfsave` changed: `save_game` (long, pins its length and
  hash at save_game.rs:1182) is SKIPPED; `save_fuzz`/`save_migrate` (fast) do run.
- `tools/sf_headless/tests/fixtures/normal_old.ron` / `normal_9_2a2.ron` changed: sf_data's lib tests read them
  with `include_str!` (`crates/sf_data/src/ai_profile/tests.rs:678-679`), but sf_data is not a reverse
  dependency of sf_headless, so the sf_data lib is not run.
Smallest fix: run `names_changed_file` over every changed non-`.rs` path (drop the `outside` filter), and let
`packages_naming` also touch a package that names a changed non-`.rs` file of another package.

### D4. `sf_render/test_gpu_options_guard` is forced into tier gpu and so never runs locally
It is a CPU-only source scan (walks `crates/*/tests` and `tools/*/tests`, test_gpu_options_guard.rs:33-41) and
the only check of the rule "no test names `Backends::`, `GpuOptions::default()` or a `GpuOptions {` literal"
(docs/conventions.md, line above the new paragraph). It names `GpuOptions::software()` in its doc comment
(lines 1-2) and in its assert message (line 61), so `target_facts` (pick_tests.py:231-235) calls it gpu and
`--check` rejects any other tier. It also reads other crates' test files, so even as `fast` it would only run
when sf_render or one of its dependencies is touched: a new GPU test in sf_game does not select it.
Smallest fix: allow an explicit override in the table (e.g. flag `cpu`, exempt from the marker check) and a
picker rule "any changed `.rs` under a `tests/` directory selects sf_render/test_gpu_options_guard".

### D5. Generated assets and their generators: the pin tests are all `long`, so both directions are skipped
`tools/sf_model_gen/tests/props_v6.rs` (header lines 1-3: every committed `assets/set_v6` file is the one a fresh
run writes, pinned by length and hash), and likewise `generator`, `models`, `vehicles`, `decor`, `far_levels`,
`shade`, `design_sheets`: 8 of 14 sf_model_gen targets are `long`. A change to `assets/set_v6/*.glb` without the
generator, or to `tools/sf_model_gen/src/**` without regenerating, runs only `arch_kit`, `paint`,
`paint_detail`, `tracked`, `vehicle_kit`, `wheeled` (+ lib). This is the design's trade-off, but the rule text
only says "`--also` for every GPU or long test the brief names or the WP's look depends on": a generator WP is
not a "look". Smallest fix: one sentence in both agent files: "a change to a generator (`tools/sf_*_gen/src`) or
to a generated asset (`assets/set_v*`, sounds, music, voice) adds `--also` for that generator's pin targets",
or a picker rule: changed path under `assets/set_vN/` or `tools/sf_model_gen/src/` selects the sf_model_gen
targets that name `set_vN`.

### D6. Shader, look-data, wgpu and golden changes skip every gpu target, and the picker does not say so loudly
All 13 shaders are in `assets/shaders/` and embedded with `include_str!` (e.g. `crates/sf_render/src/renderer.rs:32`).
A shader edit -> "crates naming assets" -> lib + fast only; 68 gpu targets land in a 70-200 line SKIPPED list
with no warning. Same for `assets/config/*_look.ron`, `crates/sf_render/src/**`, and a `Cargo.lock` wgpu bump
(`pick_tests.py:321-323` selects every crate, fast tier only). The agent text relies on the brief naming the
targets. Smallest fix: when a changed path is under `assets/shaders/`, `assets/config/*look*`, `crates/sf_render/src/`,
`crates/sf_ui/src/` or is `Cargo.lock`, print a WARNING line: "render inputs changed and N gpu targets are
skipped: name the ones that cover this change with --also (or say in the PR body why none)", and make the agent
text require that sentence in the PR body. `sf_render/terrain_readability` (long, the only cover of the
readability rule, reads shipped glb + textures) is in the same position for paint/terrain colour changes.

### D7. The compensating control is not written in the repo
Owner approved: no full local suite, and a join merges to main only when its latest push is green on Linux and
Windows. The PR weakens the local rule in both agent files but the merge condition exists only as "wording for
the owner" in the PR body. `docs/conventions.md` (new paragraph) says CI "is the full-suite judge" and nothing
about the merge gate. Until CLAUDE.md gets that line, the weaker half of the rule is live alone. Also left
contradicting the new rule: `.claude/agents/reviewer.md:12` (reviewer runs `cargo test` itself),
`docs/conventions.md:27` and `:80`, `PLAN.md:749` (builder runs `cargo test`). Fix: add the merge-gate sentence
to docs/conventions.md in this PR and have the orchestrator add the CLAUDE.md line at merge; decide what the
reviewer runs (picker, or full).

## Smaller points
- S1. `pick_tests.py:428-439` `find_bash`: when Python is started from Git Bash, `shutil.which("git")` is
  `...\Git\mingw64\bin\git.EXE` (measured here), the candidate `...\mingw64\bin\bash.exe` does not exist, and it
  falls back to bare `bash`. On this laptop there is no `C:\Windows\System32\bash.exe`, so it works; with WSL
  installed, CreateProcess would pick the WSL launcher first. Fix: also try one directory higher.
- S2. `pick_tests.py:422-424`: `git diff --name-only` with rename detection lists only the new name; a file
  moved out of crate A leaves A untouched. Add `--no-renames`. `.split()` breaks paths with spaces (none
  tracked today; use `-z`).
- S3. `--check` does not verify `long` (stated in the PR). A new target can be tagged `long` and then never runs
  locally. Cheap guard: CI lint prints a notice for every `long` row added in the diff, or the reviewer checks.
- S4. GPU markers are matched in comments and strings (D4 is the live case). Any CPU test that mentions
  `Renderer::headless` in a doc comment is forced to gpu.
- S5. `--check`/the picker's unittest run on Linux only for a pull request (`ci.yml` lint matrix); on Windows
  only at a join/main push. The PR body's "CI lint, both systems" is true for pushes, not for PRs.
- S6. Checklist item 10 in bouwer-sonnet.md says `pick_tests.py --run` without `--base`; the default is
  hard-coded `origin/join/look-v2` (pick_tests.py:469). For a PR based on main the merge base is older, so it
  selects more, not less: safe, but will be wrong-footed when the join is gone.
- S7. `cargo-slot.sh`: I found no way for the guard to test stale code. Branch switch in one worktree: git
  writes changed files with a new mtime. Deleted files: cargo's dep-info names them, so it rebuilds. Two agents
  on one slot: each sees the other's marker and re-touches all files on every command (correct, slow; cargo's
  lock serialises). Quoting is sound for the `!` in the user folder (everything quoted, no history expansion in
  a script). Side effects: after a touch `git status` re-hashes the whole tree once; and, not verified, cargo
  keys workspace crates by absolute path, so each worktree probably leaves its own copy of the workspace
  artefacts in `C:/sf-target/<slot>`: the slot grows with every worktree and needs a clean-up rule.
- S8. Design says "the script makes [a stale build] impossible"; true only while builders go through the
  script. Plain `cargo` in a worktree still uses `target/` there, which is fine.

## What was checked and found sound
- Asset RON read at run time through `SF_ASSETS` or `CARGO_MANIFEST_DIR/../../assets`: covered by the
  "sources name `assets`" rule plus transitive reverse deps (sf_data embeds the configs, nearly everything
  depends on it). Root `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.cargo/**`: every crate (fast tier).
  No `build.rs` exists in the tree. `#[path]` modules (6 uses, e.g. sim_crowd -> sf_sim/tests/common/mod.rs)
  are followed when the attribute is on the line directly above `mod`. Shared `tests/common` modules are
  followed. `.github/workflows/ci.yml` -> save_economy/save_game, `docs/bench/README.md` and
  `docs/bench/m0-2026-10-22.json` -> bench_scene: matched by last two parts. No library code reads a `.md`
  outside its package (the PR's claim holds for what I grepped: include_str!, read_to_string, join("...")).
- Tier spot-check: 11 gpu targets read (sf_render set_v5_load, foliage_cost, texture_cost, parallel_devices,
  skinning, glb_texture; sf_model_gen cutout; sf_game harvest_minimap_cost, anim_bench; sf_ui minimap_textures)
  all name a marker in code; the guard (D4) is the one wrong row. All 210 fast/long targets grepped for other
  GPU spellings: no clear case, but I did not read them one by one (sf_game sim_thread, force_fire,
  money_snapshot had the most hits on a noisy pattern). A gpu test tagged fast would run more, not less.
  `long` rows match the times quoted in the PR body; I did not open the CI logs.
- `--check` escape routes: a new target, a new package, a `[[test]] path=`, a stale row and an orphan `.rs`
  under `tests/` are all caught (metadata-driven). Lib and bin unit tests are not in the table and always run
  for touched crates and reverse deps.
- CI of #251 at the time of writing: lint (ubuntu) pass, so `--check` and the 26 picker tests pass on Linux;
  headless both systems pass, checksums-equal pass, headless-rest, save-game, save-economy pass;
  `test (game)` and `test (workspace)` still pending. No Windows lint run exists for this PR.

## Claims in the PR body without proof
- "`--config` is repeatable and passed to every cargo line, so the picker's runs reuse the slot's build":
  not run with `--config`; fails on Windows (D1).
- "slot touched on first use, not on the second": stated, no output quoted.
- "`--check` (now in CI lint, both systems)": Linux only on a PR (S5).
- M2/M4 savings: openly not measured.
- "`.md` files are named only in assert messages": true for library code; false for test code that builds the
  path (D2).

## Round 1 verification (head f8048324, 18-12-2026)

Read-only. Scripts extracted with `git show` to the scratchpad; `crates/ tools/ scripts/ Cargo.*` exported with
`git archive` to a scratch tree and `cargo metadata --no-deps --offline` read there (no build, no checkout).
Run on this Windows laptop: the picker's 43 unittests (all pass), `--check` on the real tree (ok, 278 targets),
the picker with `--paths` on 24 scenarios, 31 one-line mutations of `pick_tests.py`, and one interop run
(`cargo-slot.sh` writes the marker, Python `slot_guard` then says "same worktree, no touch": same marker text).
Not run: any cargo build or test; `--run` end to end with real cargo and `--config`.

### Per defect
- D1 FIXED. `--run` starts cargo from Python (pick_tests.py:657-663), no bash. Mutations "via bash", "config
  dropped", "no CARGO_TARGET_DIR", guard always/never touch, marker not written: all killed by the two d1 tests.
  Not proven: that real cargo accepts the quoted flag (the test fakes subprocess.run; argv is passed as a list, so
  it should).
- D2 FIXED. `content/missions/F1-M03.md` on the real tree: sf_data + sf_cutscene touched, `sf_data/buildings`
  selected. Killed: content branch off, tests not scanned. SURVIVED: the directory rule for `content/`
  (pick_tests.py:514) is not pinned, because the fake `buildings` is `fast` and runs anyway; it only matters for
  a long/gpu reader. Test gap, not a live hole.
- D3 FIXED, all three cases on the real tree (golden -> decal_gpu, sfsave -> save_game, normal_old.ron -> sf_data
  lib). Three mutations killed, each by its own d3 test.
- D4 FIXED. Guard is `fast` with `cpu,scan-tests`; a changed `crates/sf_game/tests/*.rs` selects it (real tree).
  Killed: scan-tests off, cpu exemption off, cpu-why off. SURVIVED: "cpu flag cannot be tier gpu"
  (pick_tests.py:254) has no test.
- D5 FIXED. sf_model_gen/src -> all 8 pins; `assets/set_v6/*` -> props_v6 + vehicles; `set_v5` -> generator +
  vehicles; unknown family -> all pins. Four mutations killed.
- D6 FIXED AS FAR AS IT GOES. WARNING for shaders, `*_look*.ron`, `sf_render/src`, Cargo.lock with wgpu; printed
  before and after the run. Six mutations killed. SURVIVED: "Cargo.lock with unknown diff (--paths) warns"
  (pick_tests.py:402) has no test. Coverage is narrower than the sweep asked: see N1.
- D7 FIXED in the repo files a builder may edit. Merge gate at docs/conventions.md:224; reviewer.md:12 and
  conventions.md:27, :80 now name the picker. Still open: CLAUDE.md has no merge-gate line (orchestrator adds
  it at merge), PLAN.md:749 still says the agent runs `cargo test`.
- Smaller points: S1 gone (no bash), S2 fixed (`--no-renames -z`, killed; SURVIVED: dropping the
  uncommitted-changes diff at :542 is not pinned), S3 fixed (`why` required on `long`, killed), S4 fixed by the
  `cpu` flag, S5 text corrected, S6 fixed (`--base <PR base>` in both agent files), S7 clean-up rule written.

### New points
- N1. No WARNING for other render inputs: `crates/sf_ui/src/**`, `crates/sf_game/src/**`,
  `assets/config/model_paint.ron`, `assets/textures|terrain|fx/**`, `assets/set_v*/**` print none although gpu
  screenshot targets read them (measured: 0 warnings for sf_ui/src/lib.rs, sf_game/src/main.rs, model_paint.ron).
  Smallest fix: pick_tests.py:70 add `crates/sf_ui/src/`, `assets/fx/`, `assets/terrain/`, `assets/set_v`; :398
  also match `paint` and `palette`. Not a silent wrong answer (SKIPPED list is printed, CI runs them).
- N2. Over-selection by directory name: a non-.rs file in any package's `tests/fixtures/` selects every target
  in the workspace that names `tests/fixtures/`, among them `sf_headless/save_game` (long) and four ai_* targets
  (measured with `crates/sf_data/tests/fixtures/foo.ron`: 157 targets). Same for `tests/golden`: one golden PNG
  selects 15 gpu targets of sf_render. Smallest fix: pick_tests.py:514-517 apply the directory rule only to
  targets of the file's own package (cross-package readers are already caught by the literal last-two-parts
  match and by `packages_naming`).
- N3. Over-selection for assets (known, in docs/progress.md): any `assets/**` path touches 20 crates incl.
  sf_sim -> 193-195 of 278 targets; any sf_sim source -> 140. Still far below the full suite (no gpu, no long),
  so not a reason to bypass the tool, but an art-only WP pays for all fast sim and headless tests. Follow-up:
  map `assets/set_v*`, `assets/audio`, `assets/shaders` to the crates that load them.
- N4. reviewer.md:12 gives no `--slot`: the default is `a` (pick_tests.py:613), the builders' slot. Two users of
  one slot is what cargo-slot.sh:9 forbids (each run re-touches and rebuilds; I could not prove it is unsafe,
  nor that it is safe). Smallest fix: `--slot r` in reviewer.md and conventions.md:80.
- N5. Flags: none can hide a target from local runs. `cpu` forces not-gpu, so the target runs more, never less;
  `scan-tests`, `pin` only add; `look` only adds to the warning count; a missing row defaults to fast. The one
  way to hide a target is still tier `long` with any text in `why` (reviewer reads the table diff). A GPU test
  tagged `long,cpu` would also drop out of the warning count: reviewer check, no code needed.
- N6. `slot_guard` vs `cargo-slot.sh`: same slot check, same marker path and text, same "touch tracked files
  that exist". Differences without effect: Python does not strip a trailing newline of the marker (neither
  writer adds one). Stale-code risk: none found beyond S7. Two copies of the guard must be changed together
  (said in cargo-slot.sh:17-19 and the picker docstring; no test ties them).
- N7. The picker's Git and slot tests run on Windows only at a join/main push in CI; run here on Windows: pass.

### CI at f8048324
Pass: lint (ubuntu, so `--check` and the 43 picker tests), headless ubuntu + windows, checksums equal,
headless-rest, save-economy, save-game. Pending at the time of writing: `test (game)`, `test (workspace)`.
No failure. No Windows lint run for a PR (by design).

### Verdict
YES, safe to make this the rule for all builders, once the two pending test jobs are green. All seven defects
are fixed and each fix has a test that fails without it. N1, N2, N4 and the four unpinned lines are a small
follow-up (or the reviewer's brief); none makes the picker skip a cheap test that pins the change. The
CLAUDE.md merge-gate line and PLAN.md:749 are for the orchestrator at merge.
