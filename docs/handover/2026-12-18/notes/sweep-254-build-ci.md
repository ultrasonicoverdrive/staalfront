# Sweep PR #254 (WP0.11 build and CI speed, SF_TEST_GPU=hardware)

Read-only, 18-12-2026. Head 677ad946 against base f8048324 (wp/0.10-test-tiers). No cargo run, no checkout.

## Defects

D1 (blocks CI). `crates/sf_render/src/gpu.rs:396`: `cargo fmt --all --check` fails in CI lint
(run 50201106267, job 154822381907). Edition 2024 sorts the import as
`use super::{TestGpuChoice as T, test_gpu_choice as c};`. The PR checklist item 10 says "rustfmt gpu.rs ok";
a bare `rustfmt file.rs` uses another edition's ordering than `cargo fmt`. Fix: `cargo fmt -p sf_render`.
Because lint stops at fmt, clippy and `pick_tests.py --check` / picker unit tests have NOT run in CI for this head.

D2 (adoption proof gap). Hardware run covered the sf_game GPU targets and 3 of the 32 sf_render gpu targets
(msaa_gpu, screenshot, sun_shadow_gpu). Not run on hardware: 29 sf_render gpu targets (where the pixel goldens
live: ao_gpu, decal_gpu, foliage_gpu, gear_gpu, grade_gpu, smoke_gpu, instancing_screenshot, glb_screenshot,
camera_screenshot, ...), sf_ui (2), sf_cutscene (1), sf_model_gen (1). "hardware-only failures: none" and the
adoption rule "<= 3 hardware-only failures" are proven for sf_game only. Fix: one run of
`SF_TEST_GPU=hardware` over the sf_render, sf_ui, sf_cutscene gpu tier before it becomes the default.
Also: PR body says "62 sf_game gpu targets" and "68 gpu/look targets"; scripts/test-tiers.tsv on the head has
31 sf_game gpu rows and 67 gpu rows in total (sf_render 32, sf_ui 2, sf_cutscene 1, sf_model_gen 1). Not explained.

D3 (rule vs code). docs/conventions.md:200-205 says "goldens and the measured thresholds stay software-made",
but the code only refuses `SF_UPDATE_GOLDEN`. Not guarded: `SF_SAVE_SHOTS` (48 uses; the look pictures a PR
shows and thresholds are measured from) and `SF_SAVE_BACKGROUND` (painted_tank_pictures.rs:170, input of
tools/measure_painted_pictures.py). With hardware as the builder default, PR pictures and newly measured
thresholds silently come from the GTX 1650. Smallest fix: rule sentence in the two builder files and
conventions: "pictures for a PR and any measurement for a new threshold are made without SF_TEST_GPU";
optionally print a warning in `software()` when SF_SAVE_SHOTS or SF_SAVE_BACKGROUND is set with hardware.
(SF_UPDATE_DETAIL, SF_WRITE_ANIM, SF_WRITE_TRIAL, SF_REGEN_TEST_SOUND are CPU generators: not affected.)

D4 (non-test path). `crates/sf_cutscene/src/bin/scene_frames.rs:120` (a shipped tool binary, preview videos)
calls `GpuOptions::software()`, so with the variable exported it renders on hardware; its doc line 3 says
"the software adapter". Harmless for goldens (it already falls back to hardware), but the name SF_TEST_GPU
now steers a non-test binary. Fix: one doc sentence there, or call a non-switching constructor. The other
two non-`tests/` users (sf_game/src/fx.rs:2288, runner/scene_look_tests.rs:10) are test code.

D5 (rule text). The builder files say "If SF_TEST_GPU=hardware was adopted (WP0.11), use it" (bouwer-sonnet.md:91,
bouwer-opus-low.md:36): conditional on a decision recorded nowhere in the repo; on adoption this sentence must
become unconditional or CLAUDE.md must carry the decision. `.claude/agents/reviewer.md` does not mention the
variable at all: it does not say the reviewer runs on software (it should, the reviewer is the local judge) nor
how to treat a builder's "hardware-only" list. The report format is not given: ask for test name, the adapter
line of both runs, and the failing metric. The picker prints nothing about the variable; a line in `--run`
output ("SF_TEST_GPU=hardware is set") would put it in every pasted report.

D6 (SF_ASSETS, small). `scripts/cargo-slot.sh:50` and `scripts/pick_tests.py:675` keep an inherited SF_ASSETS
without saying so. $top is computed per call, so a slot reused by another worktree gets the right assets; the
only wrong-worktree path is a variable exported earlier in the calling shell (docs/screenshots/11.11o/README.md
shows it is exported by hand at times). Fix: echo the value in the slot line, and warn when it is not
`$top/assets`. Difference: bash `${SF_ASSETS:-...}` replaces an empty value, Python `setdefault` keeps it (Rust
then treats empty as unset and misses). The only test (`test_pick_tests.py:582`) asserts `endswith("/assets")`:
it does not pin "this worktree" nor "an existing value is kept"; cargo-slot.sh has no test.
Masking: the exe-ancestor lookup of `AssetRoot::resolve` is no longer exercised locally in slot runs; CI does
not use the slot script, so CI still exercises it. `resolve_from` is pure and unit-tested with injected values.

D7 (PR body). "A PR runs Linux only, so [rust-lld] is first exercised on the join/main push" is wrong for the
`headless` job (ci.yml:230, both OSes on every event). It ran on Windows in this PR: pass. What is still
unexercised: linking dev test binaries (PDB with line tables) and proc-macro/build-script DLLs for the test
matrix on Windows.

## Checked and fine

Profile. Precedence in Cargo: named package > "*" > build-override > profile; fields merge one by one, so
sf_model_gen, sf_fx_gen and the four symphonia crates keep opt-level 3 (symphonia also gets debug=false).
"*" matches non-workspace packages only. No [profile.release]/[profile.bench]/[profile.test] block exists, the
diff adds none. CI reads the same Cargo.toml, so no workspace/CI difference. rustc has no fast-math: opt-level
does not change IEEE results; residual theoretical risk is LLVM constant-folding libm calls differently from
the runtime libm in a dependency, which the hash pins would show (Linux `test (workspace)` still pending at
the time of writing; builder reports them green on Windows). Panic locations come from `#[track_caller]`/
`Location`, not debug info; grep for `Backtrace|RUST_BACKTRACE` in crates/ tools/: none (catch_unwind users
only check that a panic happened). Side effect not mentioned: "*" also beats build-override, so proc-macro
and build-script dependencies (syn etc.) are now built at opt-level 2; could explain why the cold build only
went 768 -> 709 s. Not a defect.

CI. Keys: lint-<hash>, <group>-<hash>, headless-<hash>; rust-cache adds job id, OS and rust-env hash, so no
collisions (seen in log: `v0-rust-lint-<hash>-lint-Linux-x64-d7ea75ad-...`). The root Cargo.toml is not in
rust-cache's own "Lockfiles considered" list, so the extra hash is needed. save-if evaluates to false on
pull_request (seen in log). Consequences: (a) every PR is cold ("No cache found" in this run) until a push to
main or a join branch saves under the new hash; a PR can only restore from its base branch and main, and
wp/* bases have no push runs, so stacked PRs restore from main only; (b) a PR that edits the root Cargo.toml
(workspace deps, members, profiles) builds cold on every push of that PR. Accepted by design, worth one line
in the PR. The linker variable is in the workflow env, so every job on Windows gets it; cargo reads
CARGO_TARGET_<triple>_LINKER only for that triple, Linux ignores it (it does enter the rust-cache env hash on
both OSes, one-time key change). A linker does not change codegen: headless checksums equal on Linux and
Windows in this run. No test command line changed, so totals are unchanged by construction.

SF_TEST_GPU. Only `software()` reads it; `GpuOptions::default()` (game, sf_demo, --shots) is untouched. CI
check uses `var_os("CI").is_some()` (also true for an empty value: conservative). Golden refusal uses
`is_some()` while the 16 golden writers need `== "1"`: stricter, fine. The refusal fires in every golden test
because each calls `software()`. `HEADLESS_SLOT` is taken in `Renderer::headless` whatever the options, so one
renderer per process holds on hardware too. The println is captured by libtest and shown for failing tests;
tests also print `adapter: ...`. `test_gpu_choice` is tested on all 16+4 input combinations; `software()` itself
(the env read and the panic) has no test, by design (no env mutation in tests).

Picker. N1: prefixes and words as described; `crates/sf_game/src/` makes almost every game PR warn (intended).
Not covered by N1: `crates/sf_cutscene/src/`, `tools/sf_model_gen/src/`, `assets/icons|fonts|ui|art|scenes`.
N2: directory rule limited to the changed file's own package, two tests. N4: reviewer slot r in reviewer.md and
conventions.md, consistent. The four pins exist and read correctly. Not run by me (no cargo/python run asked);
CI has not run them either because lint stopped at fmt.

## CI state (head 677ad946, run 50201106267)

lint (ubuntu): FAIL (fmt, D1). headless ubuntu: pass. headless windows: pass (rust-lld release link).
headless checksums equal: pass. test headless-rest, headless-save-game, headless-save-economy: pass.
test workspace and game (ubuntu): pending when written. No push run contains this commit (only the
pull_request run exists), so the Windows test-matrix link is unverified.

## Verdict

Merge into the join branch: not yet; after D1 (one fmt commit) and green workspace/game jobs, yes.
SF_TEST_GPU=hardware as builder default: not yet; needs D2 (run the sf_render/sf_ui/sf_cutscene tier on
hardware once) and the D3/D5 rule sentences.
