# Conventions for agents and humans

Source of truth: `PLAN.md`, `CLAUDE.md` and `.claude/agents/*.md`. If this page
disagrees with them, they win; fix this page.

Rule of this page: the numbered rules and bullet lists state only what those
sources say (with the source cited). Anything else sits in a block labelled
**Proposal (not decided)** and is not binding until it is moved into PLAN.md,
CLAUDE.md or an agent file.

## 1. Language and naming (B8, B9)

- Code, comments, docs, commit messages and PRs are in **English** (B9).
- All game text (menus, UI, voices, subtitles) is **English** (B8). The language
  files of B8 are struck (Tijmen, 18-12-2026): no language files until a
  translation is wanted; words live in the look files (`assets/config/*.ron`),
  not in code.
- Crates use the `sf_` prefix (PLAN.md §1.1).
- Branches: work packages use `wp/<number>-<name>` (PLAN.md §12.2, CLAUDE.md), for
  example `wp/0.3-docs`; other prefixes on the remote (`agents/`, `assets/`,
  `claude/`, `content/`, `docs/`, `fix/`, `plan/`, `tools/`) are historical. Join branches are `join/<name>`.
- Further naming rules: not covered by PLAN.md.

## 2. Work package flow (PLAN.md §12.2)

1. The orchestrator (main session) starts an agent with the WP number, its
   acceptance criteria from PLAN.md and the relevant `docs/`.
2. One work package per branch `wp/<number>-<name>`, always via PR
   (CLAUDE.md). The agent works in its own git worktree/branch, writes tests
   first where possible, and runs `cargo fmt`, `clippy -D warnings`, the tests
   `scripts/pick_tests.py` selects (section 4, "Test tiers") and headless scenarios.
3. The agent opens a PR with: **what was done, how it was tested, what was
   deliberately not done.**
4. **Review gate:** the `reviewer` agent checks out the PR, runs the checks itself,
   assesses it against the WP's acceptance criteria, §5 and §12.4, and posts
   `APPROVE` or `CHANGES REQUESTED` as a PR comment. The orchestrator merges only
   after `APPROVE`; on `CHANGES REQUESTED` a fix round of `bouwer-opus-low`
   (§3) fixes the findings on the same branch and the reviewer reviews again.
5. After each phase: a short playable build and a report in `docs/progress.md`.

Parallelism (§12.3): at most two builders on the laptop and one agent that does not load it (read-only or cloud),
decision Tijmen 17-12-2026, only on WPs without overlap in crates. Work packages that change `sf_sim` (and with it `crates/sf_sim/src/checksum.rs`, `crates/sf_sim/src/world.rs`,
`crates/sf_sim/src/lib.rs` and the scenario lists in `.github/workflows/ci.yml` and `tools/sf_headless/tests/pinned.rs`)
are built one after another, not in parallel (decision Tijmen 27-10-2026). Conflicts in `Cargo.lock` or shared types are
resolved by the orchestrator.

## 3. Which agent for which job (PLAN.md §12.1)

Agent definitions live in `.claude/agents/`.

| Agent | Model / effort | Use |
|---|---|---|
| `bouwer-sonnet` | sonnet, medium | Default for every WP; works through the done-checklist in its agent file. |
| `bouwer-sonnet` with per-call `model: opus`, effort low | opus, low | WPs marked **[xhigh]** in PLAN.md §3 (since 25-10-2026); same instructions and checklist. |
| `bouwer-opus-low` | opus, low | Every fix round, started at effort low. |
| `reviewer` | opus, medium, read-only | Review gate per PR. |
| `onderzoeker` | opus, low, read-only | Research questions (crates, APIs, algorithms, asset licenses); does not review. |

By default, a WP is built by `bouwer-sonnet` at effort medium, which works through the done-checklist in
`.claude/agents/bouwer-sonnet.md` (claims backed, mutation-proof tests, measured re-pin causes,
frozen copies untouched, performance numbers, licence lines, green CI on both OSes, parallel
work, in-game screenshots for visible changes, the basics, time split from timestamps,
presentation data in RON, tests that call the production code, numbers pinned: literals for checksum-only values, the shipped RON against literals, and both sides of a data-to-sim mapping). Every fix round after
`CHANGES REQUESTED` runs on `bouwer-opus-low` at effort low and continues on the WP's own
branch. The reviewer stays on Opus at effort medium (decision Tijmen 24-10-2026, replacing
Sonnet high and the two fix-round levels of 21-10-2026). A WP marked **[xhigh]** starts the same
`bouwer-sonnet` agent with per-call `model: opus` and effort low, so it keeps the same
instructions and checklist (decision Tijmen 25-10-2026). The two supporting agents have no edit,
commit or push rights.

## 4. Quality rules (PLAN.md §5, apply to every WP)

1. No world mutation outside the sim tick. The UI issues commands.
2. No `f32`/`f64` in `sf_sim`; only `sf_math` types. CI checks this with a lint.
3. No `HashMap` iteration order in the sim; use `BTreeMap` or sorted vectors.
4. Every gameplay WP delivers a headless scenario that pins down the behavior
   (checksum regression).
5. Every visual WP delivers a screenshot test or a recorded short clip.
6. Game data in RON, not in code; adding a new unit means no Rust change.
7. Document every non-obvious game rule in `docs/rules/`.

The reviewer runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`python -I scripts/pick_tests.py --run --slot r --base <PR base>` (slot `r`, not a builder's) plus `--also` for the PR's look targets, and reads
CI for the rest (`.claude/agents/reviewer.md`); they must be green, and the WP's acceptance criteria
demonstrably met.

## 5. Determinism in `sf_sim`

Sources: CLAUDE.md, PLAN.md §5 rules 1-3, §6, WP0.1, WP1.3.

- No floats (`f32`/`f64`); only `sf_math` types (§5 rule 2; CI lint, WP0.1).
- No `HashMap`/`HashSet` iteration order; `BTreeMap` or sorted vectors (§5 rule 3;
  CI lint, WP0.1).
- No clock and no I/O (CLAUDE.md).
- `sf_ai` follows the same rules (WP9.1a): no floats, no hash collections, no clock, no I/O, randomness
  from `sf_math::Rng` only; the determinism script scans its `src/`, and it has its own `clippy.toml`.
- `crates/sf_thread_cpu` is the only crate allowed `unsafe` code: crate-level `deny`, one named function with
  `#[allow(unsafe_code)]` and a SAFETY comment; every other crate keeps the workspace's `forbid`
  (PLAN.md section 1.1, `docs/architecture.md`).
- Threads are listed as a determinism leak (PLAN.md §6). Whether the sim may use
  threads at all: undecided (see PLAN.md §6).
- No world mutation outside the sim tick; the UI issues commands (§5 rule 1).
- Determinism is checked by checksum tests on Linux and Windows in CI (§6) and by
  comparing headless checksums across both OSes (WP1.3).
- Changes to the determinism rules need approval (§12.4).

### Changes that alter checksums

- A checksum baseline updated without explanation counts as a defect in review
  (`.claude/agents/reviewer.md`: "checksums updated without explanation").
- A change to the determinism rules needs approval (PLAN.md §12.4).
- How baselines are stored (as built in WP1.2): golden checksums are committed in
  `crates/sf_sim/tests/golden.rs`, produced by a fixed scenario (seed plus a
  command script in `crates/sf_sim/tests/common/mod.rs`) and replayed on Linux
  and Windows in CI (`cargo test --release -p sf_sim` for the full-size one).
  Regenerate only for an intended behavior change, with
  `cargo test --release -p sf_sim --test golden -- --ignored --nocapture print_golden_values`,
  and explain the change in the PR. The cross-OS comparison of headless runs is the
  `headless-compare` CI job (WP1.3): `sf_headless` runs the scenarios in
  `assets/scenarios/` on both OSes, each against the value committed in
  `<scenario>.expected`, and `scripts/compare-headless-logs.sh` compares the logs.
  An intended change to the simulation updates those `.expected` files too (steps in
  `tools/sf_headless/tests/pinned.rs`).

As built in WP1.2 (`crates/sf_sim`): the only randomness is `sf_math::Rng`,
explicitly seeded (the world seed and the number of entities spawned so far give
each entity its own stream), and entities are always visited in ascending slot
index.

> **Proposal (not decided)** — not in PLAN.md, CLAUDE.md or an agent file:
> - Concrete forbidden items: `Instant`, `SystemTime`, file/network/environment
>   access in `sf_sim`; loading happens outside `sf_sim` and data is passed in.
> - Parallelism, if ever used, must give the same result as sequential execution.
> - Steps for an intended checksum change: say in the PR that and why the
>   checksum changes; update the scenario expectations in the same PR and explain
>   them; confirm Linux and Windows CI agree; treat an unexplained change as a
>   determinism bug.

## 6. What an agent does not do

- No change to the sim determinism rules without approval (§12.4).
- No new dependency without motivation in the PR (§12.4).
- No assets without a license line (§12.4).
- Never original Red Alert files (`.mix`, `.aud`, `.vqa`, extracted WAVs) in the
  repo, a release or a CI artifact (§12.4, B11).
- Never build or run the project on the home server (B6, §13, CLAUDE.md).
- Never work directly on `main` (CLAUDE.md: always via PR on a
  `wp/<number>-<name>` branch); never merge before reviewer `APPROVE` (§12.2
  step 4).

## 7. Dependencies

No new dependency without motivation in the PR (PLAN.md §12.4). The planned stack
is in PLAN.md §1.0.

> **Proposal (not decided):** the motivation states what the dependency is for and
> why the standard library or existing crates do not suffice; dependencies used by
> `sf_sim`/`sf_math` must not break determinism; license checks (for example
> `cargo deny`).

## 8. Assets and licensing (PLAN.md §10, B5, B11)

- Record the license per asset in `assets/LICENSES.md`, from the first file onward
  (§10).
- Sound: CC0 (freesound) or Pixabay (Pixabay Content License); record license,
  source URL and creator per file. No rips from Red Alert or other games in the
  repo, even if they are on Pixabay (§10).
- **B11:** original Red Alert audio (sound effects, voices and, since
  28-10-2026, music) is optional and loaded at runtime from the player's own
  files (WP11.7, WP11.4); never in the repo, a release or a CI artifact.
  Staalfront always works without it. WP11.7 and WP11.4 tests use only fixtures
  generated in the test itself. `.gitignore` excludes `*.mix`, `*.aud`, `*.vqa` and
  `/ra-original/`.
- **B5 clean-room:** use only the functional analysis, never read-and-retype EA
  code (EA code is GPL). Own name, units, graphics and music are mandatory
  (exception for original audio, music included: B11).
  Fact check against GPL sources (decision Tijmen 26-10-2026): `onderzoeker` and
  `reviewer` may consult EA or OpenRA code and data (for example OpenRA's sound
  YAML) to check single facts, such as which Red Alert file name belongs to which
  sound. They pass on only those facts in their own words, never text, tables or
  code; a builder never reads those sources. A builder may write a single checked
  fact from such a report into the repo (for example one file name in
  `assets/audio/ra_mapping.ron`), but never a list or table taken over as a whole
  or in its structure.

## 9. Commit messages

Commit messages are in English (B9). Commit style is undecided (not covered by
PLAN.md).

## 10. Testing expectations

- **Gameplay WP:** a headless scenario that pins the behavior (checksum
  regression), §5 rule 4. Tests first where possible (§12.2).
- **Visual WP:** a screenshot test or a recorded short clip, §5 rule 5. Screenshot
  tests render offscreen to PNG (Linux: Mesa lavapipe; Windows: DX12 WARP), WP1.4.
  Goldens live in `crates/<crate>/tests/golden/`; regenerate after an intended
  change with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test gpu -- screenshot::`
  and review the PNG in the diff. A missing GPU adapter fails the test.
  `SF_HW_GPU=1` (only `sf_render/tests/terrain_photo.rs`, WP11.10-0) takes the machine's own GPU
  (DX12 on Windows, Vulkan or Metal elsewhere) instead of the software adapter, for a local run where WARP does
  not finish; CI never sets it.
  `SF_TEST_GPU=hardware` (WP0.11, the local default for gpu-tier runs; measured: no hardware-only failure) makes `GpuOptions::software()` return
  `GpuOptions::test_hardware()`, so the screenshot tests draw on the machine's own video card. It is ignored
  (with a printed line) when `CI` is set and panics together with `SF_UPDATE_GOLDEN`: goldens and the measured
  thresholds stay software-made. A GPU test that fails with it is re-run alone without it; passing on WARP makes
  it a hardware-only difference, listed as such and never "fixed" by changing a threshold, golden or assertion.
  CI (lavapipe, WARP) stays the judge. PR pictures (`SF_SAVE_SHOTS`), `SF_SAVE_BACKGROUND` and any threshold
  measurement are made without it; `GpuOptions::software()` prints a warning when it is set together with
  `SF_SAVE_SHOTS` or `SF_SAVE_BACKGROUND`. Tools that are not tests (`scene_frames`) use
  `GpuOptions::software_only()`, which ignores the variable.
  Test GPU options: a test writes no `backends:` literal of its own and never uses `GpuOptions::default()`
  (it includes Vulkan and GL); it uses `GpuOptions::software()` (lavapipe / WARP) first, then
  `GpuOptions::test_hardware()` outside CI. Both use DX12 only on Windows (Vulkan hangs during adapter
  enumeration on the Optimus test laptop, same as the game window) and honour `WGPU_BACKEND`, which replaces the
  set (so `WGPU_BACKEND=vulkan` on Windows brings the hang back) but never lets GL in. Unset `WGPU_BACKEND`
  before regenerating goldens, and check the printed adapter line.
  `sf_render/tests/test_gpu_options_guard.rs` fails if a test source names `Backends::`, `GpuOptions::default()`
  or a `GpuOptions { .. }` literal.
- **Test tiers (WP0.10):** `scripts/test-tiers.tsv` lists every integration-test target of the workspace
  with its tier (`fast`, `long` = CPU and >= 20 s on CI, `gpu` = renders through the headless renderer) and a
  `timing` flag (`.elapsed()` in its sources). Locally a builder runs `python -I scripts/pick_tests.py --run`,
  which runs the lib, bin and `fast` tests of the touched crates and of the crates that depend on them, the doc
  tests of the touched crates, every target whose own sources changed and every `--also crate/target`, and
  prints the SKIPPED rest, with a WARNING when render inputs (shaders, `*_look.ron`, `sf_render/src`, a wgpu
  bump) changed and gpu or `look` targets are skipped: then the builder adds `--also` for the WP's look targets
  or says in the PR body in one sentence why none. Table flags `cpu`, `scan-tests`, `pin` and `look` and the
  `why` column are explained in the table's header. `--run` (and `scripts/cargo-slot.sh` for other cargo
  commands) keeps one target directory per builder slot and touches the worktree's files when the slot was last
  used by another worktree (cargo judges freshness by mtime). A slot directory grows with every worktree
  that used it (cargo keys workspace crates by path): delete `C:/sf-target/<slot>` when no builder is using it
  and it passes about 30 GB, or at the end of a join. Builders run the pick; CI runs the full set on every PR
  (Linux) and every join/main push (Linux and Windows). CI lint runs `pick_tests.py --check` (table complete,
  no stale rows, `gpu` and `timing` match the sources, a `why` on every `long` row, no unreachable file under
  `tests/`), `check_ci_groups.py` and the tests of `scripts/`: on Linux for a PR, on Linux and Windows for a push.
- **Time budget of the pick (WP0.114):** `pick_tests.py --budget MINUTES` (default 15, `0` = no limit) leaves
  the dearest tests of crates that only *depend* on a touched crate to CI: nearest dependent first, cheapest
  first, by the CI seconds in `scripts/test-costs.tsv`. Never cut: the lib, bin, doc and `fast` tests of a
  touched crate, a `judge` unit (sf_sim `golden` and `determinism`, sf_headless `pinned`), the sf_sim lib tests
  whenever sf_sim or one of its dependencies (sf_math) is touched, `--also`, and any
  target selected because of its own sources, a file it names, `scan-tests` or `pin`. What was cut is printed as
  `SKIPPED (over budget, CI runs them):`; both SKIPPED lists go in the PR body. A change in `sf_sim` typically
  leaves the sf_game lib tests to CI, so look at the PR's `game-lib-*` jobs before calling such a PR done.
  The table is written by `python -I scripts/ci_times.py --costs <run> <job logs>`; a new test needs no row.
- **CI groups (WP0.114):** the job `test` of `ci.yml` is cut in groups that run side by side; every test target
  runs in exactly one of them, and `scripts/check_ci_groups.py` (CI lint) fails otherwise. It also refuses
  what would hide a missing or red test (another step condition than the group, `continue-on-error`, a matrix
  `exclude`) and checks that the release and smoke commands still stand there word for word (the three release
  steps of sf_math, sf_data and sf_sim stand in the job `headless`, which runs on both systems for every PR).
  A new crate lands in `rest`, a new sf_headless test program in `headless-rest`: nothing to edit. A new sf_game
  test program must be named in the `game-tests` line (`gpu` runs in three groups of its own, so `--test '*'` is gone);
  the lint says so when it is not. The three groups cut `gpu` by module: `game-gpu-a` and `game-gpu-b` name theirs
  (`x::`), `game-gpu` takes every other one (`--skip x::`), so a new module lands there with nothing to edit; the lint
  checks that each module runs in exactly one group. Look at the cut again when a new module is slow. Giving a package its own group: add the group, its `include` line and its
  step, and one `--exclude` in `rest`. A group may take half of a package's tests by name (`-- X` and
  `-- --skip X`, the same substring match: `model-gen-structures` and `model-gen` for `structures_`, `game-lib-runner` and
  `game-lib-rest` for `runner::`); every such step ends in `| bash scripts/ci-min-tests.sh N` (with `shell: bash`),
  which fails when fewer than N tests passed, so a filter that matches nothing is a red job, not a green empty one.
  N is about half of what the step runs; lower it by hand when tests are removed on purpose.
  Cache families (`cache:` in the matrix; one group per family saves, on a push only): `workspace` (`rest`, smoke),
  `render`, `model-gen`, `game`, `headless-rest`. Cargo unifies features per command, so a group that builds
  with `-p X` needs a family of its own when its feature set differs from the saver's: `-p sf_render` and
  `-p sf_model_gen` differ from `rest` and from each other on Linux (WP0.114f; `cargo tree -e features -f '{p}[{f}]'
  --target <triple>` for each command and compare), and the dependencies were rebuilt although the cache matched.
  A changed layout is proved with `scripts/ci_times.py --counts` on the job logs of two runs: the same tests ran.
  Linux packages are installed by `scripts/ci-apt-install.sh` (WP0.114d): three attempts in one budget of 6 minutes,
  a short limit on the download only, the last attempt on the main archive. `check_ci_groups.py` requires that line in
  the job `test` and refuses `apt-get install` or `apt install` on a line of any job in `ci.yml`.
- **Test programs (WP0.12):** sf_game, sf_render and sf_model_gen set `autotests = false` and list their
  integration tests in `Cargo.toml`. Most test files are modules of a shared program, one per tier:
  `crates/sf_game/tests/gpu/` and `tests/logic/`, `crates/sf_render/tests/gpu/` and `tests/cpu/`,
  `tools/sf_model_gen/tests/fast/` and `tests/pins/`, each with a `main.rs` of `mod <file>;` lines. A test is
  named `<file stem>::<test>`, so the old `cargo test -p sf_render --test screenshot` is now
  `cargo test -p sf_render --test gpu -- screenshot::` (doc comments inside the moved files still give the old
  form). **Adding a test file** to such a crate: put it in the program directory of its tier, add one line
  `mod <file stem>;` to that `main.rs`, and its row `<crate> <program>::<file stem> <tier> <flags> <why>` to
  `scripts/test-tiers.tsv`; `pick_tests.py --check` fails on a file no target reaches, on a missing row and on a
  program whose modules have different tiers, and (WP0.13) on a `#[test]` in a program's `main.rs` (keep the
  root to `mod` lines; a `mod` line in a block comment or under `#[cfg(any())]` counts as absent). A file keeps a `[[test]]` target of its own (a file directly under
  `tests/` plus a `[[test]]` entry with a comment saying why) when it asserts on wall-clock time (`timing`; a
  shared process would load its timings with the other files' tests), changes process-wide state (a `static`
  its tests write, such as sf_game `sim_thread` and sf_render `parallel_devices`, an environment variable or
  the current directory), or is the only one of its tier and flags (sf_render `terrain_readability` and
  `test_gpu_options_guard`, sf_model_gen `cutout`). In a shared gpu program the headless renderers of all
  its files take turns through the one-per-process `HeadlessSlot` (as the tests of one file always did).
  Shared fixtures go in a helper module without tests (sf_model_gen `tests/pins/fixtures.rs` builds the model
  set once per run). The picker selects per module: a changed module runs as `--test <program> --
  <module>::`, a changed `main.rs` or helper runs the whole program, and `--also crate/<file stem>` still
  works.
- **Merge gate (WP0.10):** a join branch merges to main only when its latest push is green on Linux and
  Windows in CI (the full set); a PR into a join merges after the review gate and a green PR run (Linux).
- **Tools:** `proptest` for properties (PLAN.md §1.0; used in `sf_math` and
  `sf_cutscene`); property tests for `sf_math` (WP0.2). No snapshot crate.
- **Cross-OS:** a PR runs lint and the workspace tests on Linux; a push to a join or to
  main runs them on Linux and Windows; the headless scenarios and the checksum
  comparison run on both systems for every PR (§13).
- **Performance:** the cloud container and CI cannot measure fps (§13); the fps
  requirement is measured on the reference laptop (B10, §2.4).

## 11. Docs

- Game rules go in `docs/rules/` (PLAN.md §5 rule 7).
- Add an entry to `docs/progress.md` after each phase (PLAN.md §12.2 step 5).
- `docs/red-alert-analysis.md` and `docs/mission-inspiration.md` are source
  material, clean-room per B5.

> **Proposal (not decided):** one file per rule area in `docs/rules/` (see
> `docs/rules/README.md`); update `docs/architecture.md` in the same PR as an
> architecture change.

## 12. Engine coordinates and model axes (WP1.10)

PLAN.md §3 WP1.10 has this WP fix the engine convention here:

- **Metres, `+Y` up, the front of a model along `+X`, the ground at `Y = 0`.**
  Right-handed, so a model's right side is `+Z` (front x up).
- This matches what the engine already did: facing 0 points along `+X` and
  increases towards `+Z` (`sf_render::instancing::model_matrix`, a proper rotation,
  no mirror), and the sim's 2D `(x, y)` in cells (1 cell = 4 m, B12) is the render
  `(x, z)` in metres (`Motion::from_fixed` multiplies by
  `sf_math::CELL_METRES`).
- glTF assets are converted to it **once, in the loader** (`sf_render::glb`), from
  the axes given per pack in `assets/config/models.ron`; the renderer and the
  shaders never correct axes. The glTF spec's own front is `+Z`; the test pack
  (`assets/testpack_v1`) was authored front `+X`.
- Part joints: a turret turns about its local `+Y` (positive = front towards `+Z`,
  the facing sense), a barrel tilts about its local `+Z` (positive = muzzle up).
- Anchors (WP5.6b): an empty node (no mesh) named `muzzle`, `muzzle_l`, `muzzle_r`, ... marks where a shot leaves, one named
  `fx_smoke`, `fx_fire`, ... where damage smoke and fire start. The loader keeps them as named points in the frame of their parent
  part (a muzzle under the `barrel` follows the turret's yaw and the barrel's pitch; one under a part with no geometry moves up
  to the nearest part that stays, so a muzzle under a `barrel` joint with no geometry moves to the turret and loses the
  barrel's pitch: give the barrel a mesh). The order in the file is the order a burst alternates in. `docs/rules/effects.md` section 5.
- Vehicle motion (WP11.8b, `docs/rules/vehicle_look.md`): the `barrel` joint also carries the fixed pitch of the unit's weapon
  (`vehicle_look.ron`) and the **recoil**: after a shot the barrel slides back along its own local `-X` (the engine's front axis,
  so along the bore whatever the pitch) by a distance and in a time the look file gives, and returns. A `muzzle*` anchor under the
  `barrel` goes with it, so the flash starts at the drawn muzzle; build the barrel as one mesh with the muzzles under it. A model
  with `muzzle_l` and `muzzle_r` has one `barrel`, so both recoil together. An empty node whose name starts with `fx_exhaust`
  (`fx_exhaust`, `fx_exhaust_l`, ...) marks where exhaust smoke starts while the vehicle moves (`effects.ron`, `exhaust`): put it
  under the `hull` at the pipe, in metres in the model's frame; the first such node is used, and a model without one has no exhaust.
- A vehicle model may have a node `load` under `hull` (WP11.12h): the load of a full bin. The engine draws it as a part of its
  own that sinks and shrinks with the load (`load.steps` of `vehicle_look.ron`) and leaves it out when the bin is empty. It
  carries no team colour. `sf_asset_check` fails a `load` that hangs elsewhere.

### Levels of detail in the file (art set v4)

A model has the level roots `<id>_LOD0`, `<id>_LOD1`, `<id>_LOD2`, with the same node
structure, origin and size (the art brief). A `.glb` may store them in **either of two
layouts**, which the engine loader (`sf_render::glb::lod_roots`) and `sf_asset_check` read
the same way:

1. **One scene (preferred, what the art brief asks for):** the default scene (`scene`, else
   the first scene) holds all the roots.
2. **One scene per level (accepted):** two or more scenes, *all* named exactly `LOD0`,
   `LOD1`, ..., each with exactly one root node named `<id>_LOD<n>` with the same `n`
   (`"scenes": [{"name": "LOD0", "nodes": [0]}, {"name": "LOD1", "nodes": [5]}, ...]`). This is
   how the producer's exporter wrote art set v4 (its `scene` points at LOD0 only; its own README
   says the loader has to pick the other scenes). It is read as the same model as layout 1: the
   roots in level order, so the loaded model is identical.

Any other file (unnamed scenes, a scene that is not `LOD<n>` among them, one scene only) is
read by its default scene as before, so the checker says what is missing (`lod-roots`). A
`LOD<n>` scene with two roots, a root with another number than its scene, or two scenes with one
number is refused with a message (`glb` in the checker, a `GlbError::Invalid` in the engine).
Node names stay local to their level, as before (`hull` may appear in every level).
An optional `COLOR_0` (float, or normalised u8/u16, `VEC3` or `VEC4`; alpha ignored) multiplies the
base colour factor per vertex (baked shading, WP11.6a); it must have the `POSITION` count, and the
`team` material ignores it.

### Base-colour textures (WP11.7b)

A material may carry a glTF `baseColorTexture`. The engine loader (`sf_render::glb`) and
`sf_asset_check` read it the same way:

- **PNG, embedded or a sibling file**: the image sits in the GLB `BIN` chunk (a buffer view), or
  (WP11.12l-3, base colour only) it is a PNG file beside the GLB named by a bare `uri`
  (`"uri":"<stem>_basecolor.png"`): no path separator, no `..`, `:` or `%`, ending in `.png`
  (`sf_render::glb::sibling_image_name`). Only a file loaded by its path (`load_glb_file`,
  `sf_asset_check` on a path) reads it; loaded from bytes (`load_glb`) every image URI is refused
  ("embed the images in the GLB"). The structures of set v6 use it so the five state files share
  one image file. A JPEG is refused (the workspace has no decoder), so is any side above 2048
  (`sf_render::texture::MAX_TEXTURE_SIDE`, an engine limit).
- **UVs** are `TEXCOORD_0` (a texture on `TEXCOORD_1` is refused), glTF's convention: `v = 0` is the
  top row of the image. Nothing is flipped, in the loader or the shader.
- **Colour**: the image is sRGB (uploaded as `Rgba8UnormSrgb`, a full mip chain averaged in linear
  light, trilinear and anisotropic where the device has it, repeat wrap). The colour drawn is
  texture x base colour factor x `COLOR_0`; the texture's alpha channel is the **team mask**
  (below), never transparency.
- **One texture per part.** A part is one mesh and one material bind group: two different textures,
  or a texture and another untextured material in one part, are refused (split it into parts). A
  `team` primitive may share a textured part (its UVs are zero and the shader never textures team
  colour); a texture on the `team` material itself is refused (use the mask below).
- Other texture slots (normal, occlusion, metallic-roughness, emissive) are not read yet, and
  their images are not decoded (so they may be any format or size); `sf_asset_check` warns when a
  file has images that no material uses as base colour.
- The file's glTF **sampler** (wrap and filter modes) is not read: every base-colour texture is
  drawn with the engine's sampler (repeat, trilinear, anisotropic 16).
- A file whose name gives no budget class gets a `textures` warning instead of the budget check
  (it already fails `class`).
- **Budget per file** (`sf_asset_check::class::texture_budget`, start values, not final): largest
  side infantry 1024, vehicles, decor and wrecks 1024, buildings 2048; distinct textures (all LODs
  together) at most 2 for infantry, 4 for the rest. A 1024 texture with its mips is 5.6 MB on the
  GPU; equal images (same size and texels) upload once.

#### Team mask in the texture (WP11.7c)

A textured uniform needs the player colour inside the texture (a shoulder patch, a helmet band, a
vehicle stripe) while the rest keeps its painting.

- **Where the mask lives: the alpha channel of the base-colour PNG** (mask = `1 - alpha`: opaque
  texels keep the texture, transparent texels take the player colour, in between blends). Chosen
  over a second single-channel texture because it costs no memory (the fourth byte is already
  there and in the mips), has the size of the image by construction (so there is no size to
  validate), needs no glTF extension, no second bind-group slot and no add-on: Blender saves an
  RGBA PNG when the artist erases the team region of the image. An image without an alpha channel,
  or an opaque one, has no mask and renders exactly as in WP11.7b (the white texel of an untextured
  mesh included).
- **Shader** (`assets/shaders/scene.wgsl`): where the mask is `m > 0`, albedo = `mix(vertex colour x
  texel, player colour x brightness, m)`, brightness = the Rec. 709 luminance of the texel (linear
  light) times that of the vertex colour (baked AO). So the artist paints the team region as a
  **grey scale in the RGB channels**: white = the full player colour, mid grey 188 (sRGB) = half
  the brightness, folds and dirt painted dark stay visible; the hue of the paint is ignored. Team
  vertices (the `team` material) never read the mask and stay bit-identical.
- **Loader**: an image with any alpha below 255 on a material whose `alphaMode` is `BLEND` is
  refused ("set alphaMode to OPAQUE (the team mask) or MASK (cutout foliage)": the file would say
  transparency and team mask at once; Blender writes `OPAQUE` unless the material blends). On a
  material with `alphaMode` `MASK` the alpha is **cutout coverage, not a team mask** (WP11.11g,
  `docs/rules/foliage_look.md`); `sf_asset_check` leaves such a part out of the team-mask measure.
  An opaque image on a blending material loads as before. A PNG with **tRNS** transparency (colour key or palette alpha) is
  refused with a message: it would silently become a mask after decoding, so save an RGBA PNG on
  purpose. The shader blends by the exact alpha; a *team texel* is one with alpha below 128
  (`texture::TEAM_ALPHA_BELOW`), and only an image with at least one team texel counts as having a
  mask (`has_mask`), so a faint alpha (200 everywhere) is no team region.
  A texture on the `team` material is still refused, with a message that points at the alpha
  channel.
- **`sf_asset_check`**: the mask counts in the texture budget because it is the same image (no
  separate entry). The `team-mask` rule warns when the mask marks less than 3 % or more than 25 %
  of the **visible texels** (a texel is team when alpha < 128; visible = its centre lies inside the
  UV triangle of a LOD0 part, a texel under several triangles counting once; team vertices carry
  zero UVs and cover nothing; UVs outside 0..1 fold back into the image by whole tiles; a masked
  texture that no LOD0 part uses counts all its texels). The same rule warns when the team texels
  are near black (mean of the sRGB channels below 16 of 255): many PNG savers drop the colour under
  alpha 0 and the player colour would draw black. A mask counts as the model's team colour for the
  `team` rule only if some visible texel is a team texel. A
  faction model with a mask and no `team` material satisfies the `team` rule and is not measured
  by the top-down `team-share` rule (it has no team triangles); a neutral model with a mask fails
  `team`. The band is a documented start value, not final.
- **The mask seen from above (WP11.8a, rule `team-mask-top`).** For a model whose player colour is
  the mask alone (no `team` material) the checker also rasterises each LOD from above (512 px along
  the longer side, the highest triangle per pixel, as for the `team` material), reads the texel of
  that triangle at the pixel's interpolated UV (nearest texel, UV wrapped into the image) and counts
  the pixel as team when its alpha is below 128. It warns when the team share of the view is outside
  **5 to 40 %** or the LOD shows nothing from above; the share per LOD is the fact `mask_top_share`
  (also reported for a model with team triangles in LOD0, i.e. a `team` material some part uses,
  which is judged by `team-share` instead; an unused `team` material does not count). A
  mask on the sides or under a plain roof can pass the texel rule and still be invisible in the
  game; this is the rule that catches it. A start value, not final: the 5 % floor was set from the two
  spikes (the MakeHuman soldier 10.6 % and the spike tank 13.5 % of LOD0, pinned by
  `tools/sf_asset_check/tests/source_assets.rs` and `vehicle_spike.rs`), while the `team` material
  band is 20-40 %. Revisit it when the vehicle set comes (WP11.8d).

### Skinned models and animation clips (WP11.7e-1)

A model may carry **one glTF skin** and its animation clips. The engine loader (`sf_render::glb`,
`sf_render::skin`) and `sf_asset_check` read them the same way:

- **One skin per file**, used by every skinned mesh node of every level. The joint nodes hang under
  `<id>_LOD0` only; the skinned `body` mesh of LOD1 and LOD2 uses the same skin. The skeleton is not
  part of the LOD node structure the checker compares. A skinned mesh node's own transform is
  ignored (glTF); its vertices go into one `skin` part at the unit's origin. A skinned mesh as the
  level root is refused.
- **Limits** (engine constants, `sf_render::skin`): at most **64 joints** (`MAX_JOINTS`), **4
  influences per vertex** (`JOINTS_0`/`WEIGHTS_0`; `JOINTS_1` is refused), **32 clips**
  (`MAX_CLIPS`), and at most **2048 baked rows** (`MAX_BAKED_ROWS`, the rest pose included: 68 s of
  clips), the smallest texture side wgpu guarantees.
- **Inverse bind matrices are required** (a skin without them is refused). Weights are scaled to
  a sum of 1 and stored as unorm8 summing to exactly 255; a vertex with no positive weight is
  refused, so is a joint index past the skin.
- **Fourth joint**: the fourth joint of a vertex may carry a mark instead of a bone: joint 1 with weight 0 (`skin::TONED`) means that the tone of a man lights this vertex, so a file from another exporter must write joint 0 wherever the weight is 0.
- **Clips**: translation, rotation and scale channels, `LINEAR` (rotation: slerp) or `STEP`.
  `CUBICSPLINE` is refused (bake it to LINEAR in the exporter); morph targets and morph-weight
  channels are refused. Clips without a skin are refused.
- **Uniform scales only**: every baked joint matrix must be a rotation with a uniform scale (and a
  translation): a mirror, a non-uniform scale or a shear in a bone's rest transform or a clip's
  scale channel is refused ("joint k (a non-uniform scale; ...)"). Normals are turned by the joint
  matrix itself (no inverse transpose), which is right only then. A bone node whose own transform
  scales non-uniformly is also refused as a part transform ("part <bone>: a non-uniform scale in
  the node transform", the loader's rule for every node frame), even if its inverse bind matrix
  undoes it.
- **Frame rate**: every clip is sampled at **30 fps** (`BAKE_FPS`) at load into a baked texture
  (`Rgba32Float`, one row per frame, three texels per joint: the rows of its 3x4 matrix; row 0 the
  rest pose). A clip of `d` seconds has `N = max(1, round(30 d))` frames and `N + 1` rows: row `i`
  at `i / 30` s, the last row at `d`, the clip's last key. The shader blends two neighbouring rows
  linearly; no cross-fade between clips yet. So a `STEP` key shows as a ramp over one frame
  (1/30 s), not a jump; and when `30 d` is not whole, the last step (row `N - 1` to row `N`) covers
  `d - (N - 1) / 30` seconds of the clip in 1/30 s of play, slightly faster or slower than the rest.
- **Looping and one-shot** (`Animator::pose(.., looping)`): a looping clip runs row 0 to row `N`
  and starts again at row 0, so author a loop with its last key equal to its first. A one-shot clip
  (a death) ends on row `N` and holds its last key exactly.
- **Budget**: the baked texture counts as one texture of the file in `sf_asset_check`, its longer
  side against the class's side budget (infantry 1024: about 34 s of clips); the checker reports
  joints, clips and the baked size. The checker's geometry rules (ground, orientation, team share,
  size) stay on the rest pose.
- **Bounds**: the click box, the selection ring, the health bar, the contact shadow and the level of detail go by
  the box of the **rest pose** (`ModelBounds::rest_min`, `rest_max`), so they do not change size when a man runs or
  falls, and a clip that ends lying down does not give a standing man the ring of a lying one. Only culling goes by
  every clip: its margin is `ModelBounds::reach`, which no vertex of any level passes in any row of any clip. The box
  of all clips (`min`, `max`: per joint the box of its vertices, carried through each row and boxed again) stays for
  what needs the whole movement. For a model without a skin the two boxes are the same.
- **Not yet**: an anchor (`muzzle*`, `fx_*`) under a joint stays at its rest place, and a rigid
  mesh hung under a joint does not follow the clip.

**Why a loader change and not an import step.** The change is one function and its tests
(`glb::tests`, `sf_asset_check/tests/rules.rs`); the checker calls the loader's function, so the two
cannot disagree; and the delivered files stay **byte for byte** what the producer made (their
sha256 in the delivery's `asset_register.csv` still matches), so no repack script has to be kept,
trusted or re-run for the next delivery. The art brief will be clarified to say that one scene
is preferred; the other layout is not an error and not a warning.

### Dev look entry for a vehicle model (WP11.8-0)

`sf_game --vehicle-trial` draws the role named in `assets/config/vehicle_trial.ron` (`heavy_tank`) with the
model file named there (`source/vehicles/meridian_heavy_tank.glb`, in the pack `vehicle_trial` of
`models.ron`) for every faction, like `--anim-trial` does for the infantry rig. Render side only: the
picture's copy of the definitions changes (`sf_game::vehicle_trial::with_trial`), the world is built from the
original, no checksum depends on it, and no role of `unit_defs.ron` names the file. Off, every role looks as it
did. It does not pick a scene (use it with `--crowd --fight`, `--match` or `--sandbox`). See
`docs/pipeline/vehicles.md`.

### Unit animation: clips on unit states (WP11.7e-2)

A skinned unit model plays the clip that fits what the unit is doing. This is render side only
(`sf_render::anim`, `sf_game::anim_book`, `assets/config/anim_look.ron`): the simulation is read, never
written, and no checksum depends on it. A rigid model is never touched. Every infantry role is meant to be
skinned; `docs/rules/infantry_v6.md` ("Which roles move") lists the roles that are; `sf_game --anim-trial` draws the role `trial.role` of `anim_look.ron` (`rifleman`) with the
skinned model of `trial.model` for every faction, as a dev look entry (the generated rifleman since
WP11.7f-0; the 7-joint trial rig before).

- **Clip names** (exact, lower case): `idle`, `walk`, `fire`, `die` (`sf_render::anim::CLIP_NAMES`). `idle`
  and `walk` loop (author the last key equal to the first); `fire` and `die` play once and hold their last
  key. Any other clip name is baked but not played by a unit state.
- **Missing clips**: a state whose clip is missing plays `idle` (looping); a model without `idle` is
  drawn in its bind pose (row 0). A model with a `walk` clip but none of the others is fine; a model with
  no `fire` clip never shows the fire state at all (the shot is ignored), and one with no `die` clip goes
  at once when it is destroyed, as every unit did before.
- **State rules** (`AnimBook`, `docs` of `anim_book.rs`): *walk* when the unit moved in this tick or in
  one of the last `walk_hold_ticks` (3) before it, else *idle*; *fire* for the length of the model's
  `fire` clip after a shot of the unit (the effects queue's `Fire` event, started on the frame that shows
  its muzzle flash; the event carries the slot but not the generation, so the shot counts for the unit in
  that slot only if it is of the shooter's player and within 4 m of where the shot left; a shooter the
  player does not see is not in the book, so its shot starts nothing, whatever `shown` holds); a shot **wins over walking** (one clip drives the whole body, there are no layers
  yet, and the shot is what the player reads at a distance); a unit that **stands still** then holds the last frame
  of the clip, its aim, until `fire_hold_seconds` (1.2) after the shot, so it does not look around between two shots of
  a fight; one that walks does not: its legs go as soon as the clip ends; *die* beats everything.
- **Death**: a unit destroyed **without a wreck** (the sim's `Death` has `wreck: None`, not a structure;
  today only infantry, whose size is under `wreck_min_size`) stays in the picture, plays `die` once and
  holds its last frame for `die_hold_seconds` (4 s), then goes. Before this WP such a unit vanished at
  once (the death flash and sound are unchanged). A unit that leaves a wreck (vehicles) is replaced by
  its wreck at once as before; a unit that merely disappears (fog, a transport) does not die on screen.
  The dying unit is drawn as a motion of its own (slot one past the highest slot of the tick's motions
  plus `n`, generation `u32::MAX - 2`, so the instancer's per-slot tables do not grow; that id moves when another corpse goes or the highest
  slot changes, so its LOD hysteresis slot can jump, which is cosmetic) and is not an
  entity. It is **inert** (`Motion::with_inert`): never picked, never highlighted, left out of a drag
  rectangle, and given no icon (so at the icon zoom a corpse is not drawn at all, it has no model there
  and no icon). It keeps its contact shadow: it is still a body on the ground. The sim knows nothing of
  it. A restart or a load starts with a new book: no pose and no corpse survives (a save holds the world,
  not the picture), so after a load every unit is idle and nothing lies dying. `SimSnapshot::deaths` is lossy
  when the sim thread publishes several steps at once: a death missed there is a unit that vanishes as
  before. Gap: a dying unit is not hidden by fog if the player stopped seeing its cell in that tick.
- **Walk speed**: the `walk` clip plays at `ground speed / stride_speed` (`anim_look.ron`, 1.9 m/s for
  the trial rig: two 0.95 m steps in its 1.0 s clip), the ground speed being the metres the unit moved
  over the last tick divided by the tick period (so metres per second), clamped to `walk_rate_min..=walk_rate_max` (0.5 to 2.0). A
  held pause keeps the last rate; the clip time is rebased when the rate changes so it does not jump. One
  stride speed is the default (`stride_speed`); a model that walks at another speed has its own value
  in `stride_speeds` of `anim_look.ron`, keyed by the file's path relative to `assets/` (pack directory
  plus file name, as `trial.model`; a key that names no file of `models.ron` is refused by a test)
  (`AnimLook::stride_speed_of`, `walk_rate_at`; WP11.7f-0). The `AnimBook` holds it per shape
  (`set_strides`, `stride_of`); the runner sets it for every shape whose model file has an entry
  (`Roster::model_file_of`, `anim_book::model_strides`; WP11.13c). A skinned file of the roster without an entry fails
  `every_skinned_file_of_the_roster_gets_its_own_stride`.
- **Phase**: every unit starts its looping clip at `hash(entity id) * clip length` (a fixed integer hash,
  `anim_book::phase_fraction`; no random state, no clock), each time its base state changes, so a squad
  that sets off together does not step in lockstep.
- **Time**: the animation clock is `(tick - 1 + alpha) * tick period` seconds, the interpolation clock the
  picture already uses (`Runner::render`: `interpolation_alpha` of the newest snapshot). While the sim
  keeps up that is wall time. A paused game publishes no new tick and alpha is capped at 1, so the clock
  holds and every clip with it (`a_paused_game_holds_the_clock_and_so_every_clip`). **There is no
  game-speed setting** (the tick is a fixed 50 ms), so nothing scales with one; if a unit moves faster
  per second its `walk` clip plays faster (the walk rate), the other clips run at wall rate, and a sim
  that falls behind slows or holds them as it does movement. The first tick after `start_paused` steps
  the clock back by one period (tick 0 at alpha 1, then tick 1 at alpha 0); a base clip is held at its
  start while the clock is before it, so nothing runs backwards. A test passes the clock itself (`FrameView::with_anim_clock`), so a screenshot is a fixed
  picture. The instancer asks an `AnimSource` (the `AnimBook`) for each unit's `AnimPose` by id and
  resolves the state at the frame's clock (`AnimPose::resolve`), so the end of a shot needs no tick.
- **Default game**: the book tracks the units whose model is skinned and no other
  (`the_default_game_tracks_the_skinned_roles_and_no_other`). A game with no skinned model loaded leaves it inactive:
  no death notes, no `AnimSource` in the frame, no `on_fire` work (`with_no_skinned_model_the_book_reads_nothing`).
- **No cross-fade** yet: a state change is a cut. A later item, with layered upper/lower body clips.
- **Trial rig**: `assets/dev_anim_v1/trial_rig.glb` is written by
  `sf_render::glb::skinned_writer::trial_figure` (seven joints, 8 boxes, 96 triangles, the four clips;
  `cargo test -p sf_render --test cpu -- unit_clips::` with `SF_WRITE_TRIAL=1` rewrites it and the test compares
  the file with the generator). It has a `team` chest plate. It is in the pack `anim_trial` of
  `models.ron` and in no role of `unit_defs.ron`. Since WP11.7f-0 `--anim-trial` draws the generated
  rifleman below (`trial.model`, pack `anim_rifleman`); the trial rig stays for the engine tests.
- **The generated rifleman (WP11.7f-0)**: `assets/dev_anim_v1/meridian_rifleman_anim.glb` is written by
  `sf_render::glb::rifleman_clips::generate` from `assets/source/makehuman/meridian_rifleman.glb` (never
  changed): the same nodes, skin, meshes and texture, plus a rifle and the four clips `idle` (2.0 s loop),
  `walk` (a **jog**, 0.6 s loop, 18 frames), `fire` (0.4 s, once) and `die` (1.1 s, once, held). `cargo test -p
  sf_render --test cpu -- rifleman_clips::` with `SF_WRITE_ANIM=1` rewrites the file; the test compares the file
  with the generator by value: the JSON is equal (only accessor min/max are cleared), every non-float byte is
  equal (texture, indices, skin integers) and every float is within 1e-5, because the platform maths library
  rounds `sin`/`cos` differently in the last bits (Windows CI). Poses are written as world-space rotations on top of the bind pose
  (the bone nodes carry Blender bone roll) and solved with two-bone IK for legs and arms, and every frame
  is a key, so each baked row is the exact pose. **16 joints have rotation channels** (Root, pelvis,
  spine_02, head, both upper arms, lower arms, hands, thighs, calves, feet) and **`Root` also has a
  translation channel** (the body drops over bent knees and falls to the ground; deviation from "rotation
  only" in the brief). Everything else stays at the bind pose. Figure axes: +X forward, +Y up, +Z right.
  Walk: the rifleman of `unit_defs.ron` moves at 0.7 cells/s = 2.8 m/s on grass (`speed_per_tick`, 4 m a
  cell, 20 ticks/s; the `foot` class is 1.1x on road and 0.8x on ore), so a walk (about 1.3 m/s) would be
  clamped to the `walk_rate_max` of 2.0 and slide. The clip is therefore a jog: 0.6 s per cycle, a foot on the
  ground for 45 % of it (both feet are in the air for a moment), travelling 0.756 m back along the body, so the
  stride speed is 0.756 / (0.45 x 0.6 s) = **2.8 m/s** (stride 1.68 m per clip, 0.84 m a step) and the rate is
  1.0 on grass, 1.1 on a road and 0.8 on ore, never clamped. `anim_look.ron` carries 2.8 for the file; the
  generator test pins the constants, the RON value and the unit's speed from `unit_defs.ron` (the three agree).
  Foot slide at that speed, both feet, measured on the baked joints: 0.0005 mm over the flat phase and the whole
  stance (rows and quarter frames in between), 10 micrometres is the limit. Rifle: 39 triangles in LOD0, 6 in LOD1, none in
  LOD2, weight 1.0 on `hand_r` (skinned vertices, one skin per file), UVs on a dark-metal patch painted
  into the top-left 48 px of the same texture (no second material); totals 1499 / 250 / 57. The level
  roots are named `meridian_rifleman_anim_LOD<n>` (the checker wants the file stem). Constants in the
  generator are asset-authoring constants, pinned by the value compare of the generator test (floats within 1e-5); what the game tunes is in RON.
- **Quaternius Universal Animation Library**: not used. UAL 1 and 2 (Standard, CC0, quaternius.itch.io
  and quaternius.com, UAL 1 v3.0 of 16-06-2026, both read on 29-11-2026; the same rig and meshes in both) share one mannequin of **65 joints** (the
  engine takes 64) and **13,744 triangles** in two meshes (the infantry budget is 1,500), and neither
  library has rifle clips (UAL 1 has pistol idle, shoot, reload and `Death01`; UAL 2 has none for guns).
  Dropping a joint and decimating the mesh would need a mesh tool (Blender is out of scope), and the
  pistol clips would not be the rifle poses the infantry needs.
