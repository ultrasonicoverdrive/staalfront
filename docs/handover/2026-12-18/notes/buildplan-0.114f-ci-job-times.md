# WP0.114f build plan: shorter CI jobs (render, model-gen, headless-save, game-tests)

Sources: `.github/workflows/ci.yml`, `scripts/test-costs.tsv`, `scripts/ci_times.py` on the job logs of PR #298 run 51233317218 (Linux) and `main` run 51228533984 (Windows). Nothing was compiled or run.

## Where the time goes (seconds)

| Job | Setup + cache | Build | Tests | Slowest program |
|---|---|---|---|---|
| render, Linux | 36 | 168 | 370 | `terrain_readability` 224, `gpu` 134 |
| model-gen, Linux | 36 | 163 | 346 | `pins` 333 |
| headless-save, Linux | 31 | 58 | 453 | `save_economy` 268, `save_game` 185 |
| game-tests, Linux | 36 | 113 | 325 | `gpu` 169, `fog_screenshot` 42 |
| rest, Linux | 35 | about 196 + 80 release | about 80 | release steps 117 in total |
| game-tests, Windows | 50 | 184 | 1852 | `gpu` 1415, `fog_screenshot` 252 |
| render, Windows | 59 | 303 | 1166 | `gpu` 736, `terrain_readability` 375 |
| model-gen, Windows | 62 | 310 | 366 | `pins` 351 |
| headless-save, Windows | 42 | 117 | 519 | `save_economy` 298 |

Libtest prints no per-test time. The "slowest tests" below are the largest gaps between result lines, so they are an indication only.

- **render:** dust body limit 82, haze and bloom halo 46, gunboat 27, structure shadow 15, grade limits 15. All are in `terrain_readability`.
- **model-gen:** `decor::the_set_holds…` 55 (first use of the shared model set), then the `structures_*` "committed files are what a fresh run writes" tests at 27–30 each.
- **headless-save:** `the_coverage_record_is_pinned` 106, `silo_continues_through_saves` 39.
- **game-tests, Windows:** `hud_draw_calls` 181, `damage_screenshot` 122, fog ghost 97.

## Findings

1. **render and model-gen rebuild their dependencies on every run.** The cache restores with a full match, yet naga, wgpu-hal, wgpu-core, wgpu, egui and vello_cpu compile again. That costs 76 s and 63 s on Linux, about 160 s and 120 s on Windows. The likely cause is that the `workspace` cache is saved by `rest` (`--workspace --exclude …`), which resolves other features than `-p sf_render`. The `game` and `headless-rest` families do not have this.
2. **`save_economy` runs each of its 12 scenarios twice.** Once in `<name>_continues_through_saves`, and again, in series on one thread, inside `the_coverage_record_is_pinned` with the same `EVERY`.
3. **`terrain_readability` is CPU-only f64 work at opt-level 1.** `graded_margins_hazed` rebuilds `body(light, model, level, pitch)` and `terrains(light)` for every haze, dust and halo case, though neither depends on the case.
4. **`headless-save` runs two programs in series.** So does `game-tests` (14 programs), where `gpu` is half the test time.
5. **`pins` already shares its model set (WP0.114b).** The `structures_*` modules use their own fixtures and not `model_set()`, and are about half of `pins` (176 of 333 s by the cost table). A filter split duplicates no fixture, and `check_ci_groups.py` already allows `-- X` with `-- --skip X`.
6. **`rest` spends 117 s on three release steps.** The `headless` job already builds sf_math, sf_data and sf_sim in release.
7. **Build versus tests:** on Linux, build is 11–31 % of a job. Apart from finding 1, test time is worth more. Profile, linker and `-j` changes are not worth it: rust-lld is already used on Windows, debug info is already line tables only, and the runners have 4 cores.
8. **Concurrency:** the workflow sets no `max-parallel`, and `concurrency` only cancels older runs of the same ref. A PR starts 13 jobs, a push to `main` 24. On `main`, four jobs started 2–3.5 minutes late, which fits an account limit of 20 concurrent jobs.
9. **WP0.114e:** the sf_game programs `gpu`, `fog_screenshot`, `effects_screenshot` and `props_view` can win, if the cache sits in the load path they call. render wins only if it sits in sf_render. model-gen and headless-save do not win.

## Goal

Longest Linux job on a PR at most 6 minutes, down from 9 min 37 s (game-lib-runner is left to WP0.114e).

## Steps, by gain per hour (first PR, 8 h including 1 h measuring and docs)

| # | Step | Hours | Expected |
|---|---|---|---|
| 1 | Own cache families `render` and `model-gen`, each saved by its own group | 0.5 | render −1.2 min, model-gen −1.0 min; Windows −2.5 and −2.0 |
| 2 | Split `headless-save` into `save-economy` and `save-game` | 0.5 | 9.1 → 6.0 and 4.6 min |
| 3 | Move the three release steps from `rest` to `headless`, each still its own `cargo test --release -p …` | 0.5 | rest 6.6 → about 4.7 min; headless +1.5 min, and it now runs on Windows per PR too |
| 4 | `gpu` program of sf_game as its own group `game-gpu` | 0.5 | 8.0 → about 5.2 and 5.2 min |
| 5 | Split `pins`: `model-gen-structures` (`-- structures_`) and `model-gen` (`-- --skip structures_`) | 1 | 9.1 → about 5.3 min each |
| 6 | `save_economy`: one memoised run per scenario (`OnceLock` per name, data only) that asserts the claims and records coverage; the coverage test unions the 12 | 2 | program 268 → about 150 s |
| 7 | `terrain_readability`: memoise `body` and `terrains` per light, keyed on all light bits | 2 | program 224 → 120–160 s (estimate); render about 6 min |

If step 7 misses, split `terrain_readability` into its own group (0.5 h): 4.6 and 5.9 min.

Second PR, Windows on `main`: cut the sf_game `gpu` program in two by module filters (35 → about 17 min), then the sf_render `gpu` program. Measure `[profile.dev.package.sf_sim] opt-level = 2` first; it is the owner's choice.

A second build costs 60–100 s plus 36 s setup per extra job. A PR goes from 13 to 16 jobs, `main` from 24 to 30, so `main` queues longer.

## Tests and mutations

- `python -I scripts/ci_times.py --counts` on the logs before and after must be identical: the same passed and ignored per program.
- `check_ci_groups.py`: remove one `--test` from a group, then name it in two groups; both must fail.
- Step 6: remove one name from `want`; falsify one claim. Each must fail. Coverage is recorded only at the every-97 saves, so the pinned set is unchanged.
- Step 7: the `--nocapture` output must be byte-identical before and after. Mutation: key the memo on the preset name only; the `dimmed` cases must then differ.

## Measuring

Run `ci_times.py` on the PR's job logs, then regenerate `scripts/test-costs.tsv` with `--costs`. Step 1 only shows after the merge, because a PR saves no cache. Check on the first `main` run that render and model-gen list only workspace crates under `Compiling`.

## Commands

```
python -I scripts/cargo_slot.py a test -p sf_headless --test save_economy
python -I scripts/cargo_slot.py a test -p sf_render --test terrain_readability -- --nocapture
python -I scripts/cargo_slot.py a test -p sf_model_gen --test pins -- structures_
python -I scripts/cargo_slot.py a test -p sf_model_gen --test pins -- --skip structures_
python -I scripts/check_ci_groups.py
python -I scripts/pick_tests.py --check
```

## Risks

- **Cache budget:** four more caches of about 360 MB against GitHub's 10 GB.
- **Step 6:** claim saves could add coverage if they are recorded.
- **Step 3:** the `REQUIRED` command list in `check_ci_groups.py` is tied to the `test` job and must move with the steps.
- **Queueing:** more jobs on `main`, and when two PRs run at once.

## Not verified

- The cause of the dependency rebuild is inferred from the logs, not proved.
- Gains for steps 6 and 7 are estimates; no profile was taken.
- Per-test seconds are gaps, not durations.
- The limit of 20 concurrent jobs is GitHub's documented free-plan limit, not something the workflow states.
- The WP0.114e branch is not on the remote, so where its cache sits is unknown.
- Why `hud_draw_calls` takes 181 s on Windows was not investigated.

## WP number

WP0.114f, branch `wp/0.114f-ci-job-times`. PLAN.md has 0.114 A–C; d and e are taken.
