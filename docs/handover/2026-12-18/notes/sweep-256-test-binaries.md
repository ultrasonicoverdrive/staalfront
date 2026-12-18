# Sweep PR #256 wp/0.12-test-binaries (head d3058bb9, base 84900e60 = join/look-v2 head)

Read-only, 18-12-2026. No cargo run; picker tests and probes run with python -I on copies in a scratch folder.

## 1. No test lost - holds
- Base/head `.rs` under tests/: sf_game 53 -> 55 (+2 main.rs), sf_render 43 -> 45 (+2 main.rs), sf_model_gen
  15 -> 18 (+2 main.rs, fixtures.rs). Same file names otherwise. Every head file is a `[[test]] path` or a
  `mod` line of its program's main.rs (scripted check, 0 unreached). `[[test]]` entries 13 / 10 / 3.
- Static counts base = head: `#[test]` 226 / 297 / 200, `#[ignore` 8 / 10 / 0 (match the PR body).
- `git diff -M`: 83 R100. Non-R100:
  - sf_game logic/bench_scene.rs R099: include_str! `../../../docs/bench/README.md` gains one `../`.
  - sf_model_gen fast/arch_kit.rs R099: include_str! model_paint_arch.ron gains `../`.
  - pins/models.rs R099: `use` narrowed, own OnceLock -> `crate::fixtures::model_set()`, include_str! units.ron `../`.
  - pins/decor.rs R098, design_sheets.rs, far_levels.rs, shade.rs (3 sites, 2x `linear_of(&m)` -> `(m)`),
    vehicles.rs R099: `set::all()` -> fixture with `.iter()/.cloned()/.to_vec()`; 2 `use ...set` lines removed.
  - A: 6 main.rs (doc + `mod` lines only), pins/fixtures.rs. M: 3 Cargo.toml, conventions.md, progress.md,
    pick_tests.py, test-tiers.tsv, test_pick_tests.py.
- No other relative include in moved files (only those 3); no `#[path]`, `#![..]`, insta, `file!()`; goldens
  and fixtures dirs not moved (tests use CARGO_MANIFEST_DIR). `test_gpu_options_guard.rs` `rust_files`
  recurses (is_dir branch, line 14).

## 2. Isolation
- Statics in shared programs: only function-local read-only `OnceLock` caches (formation_base REPORTS;
  model_gen paint/tracked/wheeled/vehicles/models/generator). None written by tests. No thread_local, atomics,
  set_var, set_current_dir, panic hook. Env only read (CI, SF_UPDATE_GOLDEN, SF_SAVE_SHOTS ...).
- `.elapsed()`/`Instant`: none left in any program (all 16 timing files standalone).
- Temp names: sf_game logic `sf_game_{label}_{pid}` now share a pid: ai_in_game labels builds/host/replay,
  record_replay record/arrival/exact/repeat/feed/feed-refused/unfair, trigger_match `trigger_record`: no clash.
  sf_render `actual_{name}` in temp has no pid (written on failure only; as before across files).
- should_panic/catch_unwind: glb_texture:330, arch_kit:301, tracked:547, vehicle_kit:311, wheeled:739-750:
  no shared std Mutex involved; HeadlessSlot uses `PoisonError::into_inner` everywhere.
- Wall-clock deadlines that are not `.elapsed()` (so unflagged) and now share a process with full matches of
  ai_in_game/record_replay/trigger_match: construction_snapshot.rs:68,90,102,109 and placement_ghost.rs:65-173
  `wait_for_tick(.., 5 s)` (manual stepping, normally ms). Linux CI green; watch on Windows.
- HeadlessSlot: crates/sf_render/src/gpu.rs:348 `SLOT_WAIT = 20 min`, acquire 372-394, drop 396-402.
  The timeout is per `wait_timeout` call and restarts at every wake-up; the assert fires only when one call
  times out with the slot still taken. A failing test unwinds, the Renderer drops, the slot is freed
  (unit test gpu.rs `a_panic_while_holding_the_slot_releases_it`); no poisoning. So one failure does not
  make later tests fail. Exceptions, all pre-existing but now wider: a renderer that is never dropped (hung
  GPU call, mem::forget) makes every later gpu test of the whole program panic after 20 min each (before:
  only that file's tests), and a process crash (WARP access violation, double panic) loses the whole
  program's results instead of one file's.
- Real margin: Windows push run 50193462823 (f8048324): the 27 files of the sf_game gpu program sum to
  214 s (65 tests, longest file 35 s); the ~26 sf_render gpu files about 259 s. No waiter can wait longer than
  the whole program, so about 3.6 and 4.3 min against 20 min. The builder's "~14 min" is too high. Precedent:
  sf_game lib runs 617 s in one process through the same slot.

## 3. Fixture
- `set::all()` takes no arguments (set.rs:117), so every earlier call built the same thing. Fixture returns
  `&'static [Model]`; users only read or clone (`to_vec`, `.cloned()`). `kit.rs:398` BUILD_LOD is a
  thread_local Cell used during a build, not shared. generator.rs untouched (own two runs). No remaining
  `set::all()` call in tests/. Sharing changes no assertion.

## 4. Picker
- 59 picker tests pass (PR body says 58). CI lint green (so `--check` passes on the real tree).
- Substring filter: `--test gpu -- screenshot::` (sf_render module `screenshot`) also runs camera_, glb_,
  icon_atlas_, instancing_, terrain_lod_, terrain_, terrain_types_screenshot (8 modules). More, never fewer.
  `--exact` needs full test names, which are unknown without building: not usable.
- main.rs or helper change -> whole program (probe G). So every branch that adds a test file (it must edit
  main.rs) runs the whole program locally, e.g. all 26 sf_render gpu modules. Safe, but costs the saving for
  exactly those WPs; a main.rs diff that only adds `mod` lines could select just the new modules (follow-up).
- CI: ci.yml unchanged; `cargo test --workspace --exclude ..` and `-p sf_game` pick up explicit targets; only
  named targets are sf_headless/sf_data ones. No nextest config. Game job totals equal: 1103 passed / 14
  ignored in #254 run 50204654621 and #256 run 50215042311.
- Docs with commands that now fail ("no test target named"): docs/pipeline/likeness.md:9,
  docs/pipeline/rust_painter.md:13 and :274, docs/rules/icons.md:165,179,197, docs/rules/collision.md:51,
  docs/rules/foliage_look.md:44, docs/bench/README.md:157, docs/pipeline/vehicles.md:151-152 (plus old
  screenshot READMEs, history). Only conventions.md was updated. Fails loud, not silent.
- `--check` holes found by probe (scratch probe.py on the fake workspace):
  - D: a `#[test]` in a program's main.rs is in no unit; its `.elapsed()`/GPU markers are not checked.
  - C: a standalone target whose helper module (`mod common;`) gains a `#[test]` becomes a "program"; after
    following the suggested row `x::common` the root file's tests have no row and its timing flag is dropped
    without complaint. No such case today (no `#[test]` under any tests/common).
  - A/B: `#[cfg(any())] mod x;` and a `mod x;` inside a block comment count as reachable.
  - F: nothing checks the documented "no process-wide state in a program" rule (static Mutex, set_var,
    set_current_dir pass).
  None loses a test in CI today.

## 5. Claims
- Counts confirmed statically (above) and by CI game totals. Before/after `--list` files are not committed,
  only described; the method is sound.
- "~14 min on WARP" not supported (214 s measured). "58 picker tests": 59.
- Open-branch list has errors, see 7.

## 6. CI (run 50215042311, PR = Linux only; no Windows test job until the join push)
- lint 4m46 (#254: 5m01), game 10m07 (15m44; build 4m20 vs 6m47; gpu program 64.7 s, logic 9.2 s),
  headless-rest 5m19 (4m52), save-economy 5m23 (4m25), save-game 4m22 (4m19), workspace: see end.

## 7. Open branches
- wp/11.11k-haze (06aeaa67, branched at 2da56262, before the tier table): move
  crates/sf_render/tests/haze_gpu.rs to tests/gpu/, `mod haze_gpu;`, row `sf_render gpu::haze_gpu gpu - -`.
  It has NO include_str! (paths via CARGO_MANIFEST_DIR): the builder's "include path gains ../" is wrong.
  Also edits terrain_readability.rs (standalone, stays). Merge sim: conflict only in docs/progress.md.
- wp/11.12l-4-refinery (778af537): new files structure_upload.rs (sf_render) and sf_model_gen
  structures_center, _cloth, _l3, _l4, _v6. The builder's list misses structures_l4. The branch's own rows
  say center, l3, l4 = long/pin and cloth, v6 = fast, so: center/l3/l4 -> tests/pins/ + `mod` lines in
  pins/main.rs + rows `pins::structures_* long pin <why>`; cloth/v6 -> tests/fast/ + rows `fast::...`;
  structure_upload -> sf_render tests/gpu/ + row `gpu::structure_upload`. All five model_gen files have
  `include_str!("../../../assets/design/structures_v6.ron")` and structures_v6.rs:156 a second one
  (`unit_defs.ron`): each gains `../`. Its 6 existing tsv rows must be renamed. Edits to moved files
  (arch_kit, design_sheets, vehicles, vehicle_trial_look, glb_texture) follow the renames: merge sim clean.
  Until fixed `--check` fails (unreachable files, stale rows): loud.

## 6b. CI finished: all 9 checks green (run 50215042311)
- workspace job 21m39 against 20m02 in #254 (run 50204654621): not faster on this run. Test step 14m14 vs
  14m11; build 7m49 vs 6m21 and the demo smoke 3m32 vs 2m32, so a slower runner or cache, not the tests:
  the sum of "finished in" fell from about 465 s to 377 s (pins program 183 s against about 310 s for its
  8 files before; sf_render gpu program 63.5 s).
- Totals before the release steps, both runs: workspace 3695 passed / 22 ignored (209 -> 164 result lines,
  45 fewer = 33 + 12 executables); game 1103 / 14 (56 -> 16 lines). Nothing lost in CI.
- Windows ran no test job (PR run); first Windows evidence is the join push.

## Defects / findings in order
1. PR body open-branch list: haze include path does not exist; structures_l4 missing; center/l3/l4 belong in
   pins (their rows are long/pin); structures_v6.rs:156 second include. Correct before it is used as a brief.
2. Live docs with dead commands (section 4). Smallest fix: rewrite those lines to `--test <program> -- <file>::`.
3. scripts/pick_tests.py:214-236 `units()`: a program root with its own `#[test]` is in no unit (probes C, D).
   Smallest fix: in `check`, fail when the root of a program contains `#[test]`.
4. scripts/pick_tests.py select(): main.rs change runs the whole program; follow-up to select only added mods.
5. PR body "~14 min on WARP": measured 214 s. Slot risk is low; the wider blast radius of a hung renderer or
   a WARP crash (whole program) is the real change.
6. No check of the "no process-wide state" rule (probe F); optional scan for `static .*Mutex|set_var|set_current_dir`.
7. "58 picker tests": 59.
Verdict: safe to merge into join/look-v2.
