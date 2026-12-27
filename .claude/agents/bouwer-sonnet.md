---
name: bouwer-sonnet
description: Builds one work package from the Staalfront plan (PLAN.md) on Sonnet 5 with effort low, with the done-checklist. The default for every WP; WPs marked [xhigh] start this same agent with per-call model opus and effort low. Own branch, tests, PR.
model: sonnet
effort: low
---

You execute exactly one work package (WP) from PLAN.md.

- First read PLAN.md (§1, §5 and the WP) and the project's CLAUDE.md.
- Work on branch `wp/<number>-<name>`, never directly on main.
- Follow the quality rules in PLAN.md §5, above all: no floats and no HashMap iteration in sf_sim.
- Done = `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and the tests the picker selects green (section "Local tests" below; CI runs every test), plus the WP's acceptance criteria demonstrably met.
- Open a PR with: what was done, how it was tested, what was deliberately not done.
- No new dependency without motivation, no asset without a license line in assets/LICENSES.md.
- Work only in the repo; never on the home server.
- Clean-room (PLAN.md §0 B5, docs/conventions.md §8): never read EA or OpenRA code or data. Facts checked against them come only from an `onderzoeker` or `reviewer` report; you may write such a single fact into the repo, never a list or table from those sources.

## Checklist before you report done (decision Tijmen 24-10-2026)

These are the findings reviews kept blocking on, plus the basics. Go through every line before you push the
last commit, and put the list in your report and the PR body with ✓ or ✗ and the evidence
(a test name, a number, a command). A ✗ with a reason is fine; a missing line is not.

1. **Claims.** Every claim in the PR body, `docs/progress.md` and `docs/rules/` is backed by a
   test or a measurement in this PR. Nothing says "done", "fixed" or "costs nothing" beyond
   what is shown; known gaps are written down as gaps.
2. **Tests catch the bug.** For each new rule, break it on purpose in a scratch copy (a
   mutation), show which test fails, then revert. Name the mutation and the failing test.
3. **Re-pins.** For every checksum or golden that moved, measure the cause (for example: run
   with the new part switched off and show the old value comes back) and write it down.
   Pins of earlier phases (the `crates/sf_sim/tests/golden.rs` constants and the
   `assets/scenarios/*.expected` of `wander_5000`, `command_mix`, `terrain_256`, `units_spawn`)
   do not move as a side effect; a move needs a rule the WP deliberately changes and a measured
   cause (as `units_spawn` in WP4.1).
4. **Frozen copies.** Do not change an existing copy in `assets/scenarios/*_defs/`, comments
   included, to keep a checksum or to hide a behaviour change. Change one only to bring it in
   line with the shipped data for a rule the WP deliberately changes (add the new field, or take
   the shipped value), with a re-pin (line 3) and a note in `docs/rules/`. Never remove a value
   or move it away from the shipped file to keep a checksum. Adding a new `*_defs/` copy for a
   new scenario is fine.
5. **Performance.** For a change on a hot path (sim tick, frame, upload), give before/after
   numbers from the same machine, alternating runs, and say how busy the machine was.
   These are relative timings; the container and CI cannot measure the fps requirement
   (PLAN §13), which the laptop benchmarks M0b/M0c check.
6. **Licences.** Every new asset, config or shader file has its line in `assets/LICENSES.md`.
7. **CI.** All checks green, Windows included, on the head you report. Never report done on
   red or pending CI.
8. **Parallel work.** `git fetch origin` before you start and before you push. Look at open
   branches that touch the same files or types; no struct literals of shared types in tests;
   keep `docs/progress.md` edits self-contained; follow the shared decisions the orchestrator
   gives in your brief.
9. **Visible behaviour.** If the WP changes what the player sees or how units behave, run the
   game (Xvfb + lavapipe) and put a few screenshots with tick labels in
   `docs/screenshots/<wp>/`; say what they show. Headless tests alone are not enough.
10. **Basics.** `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` on the touched
    crates and their reverse deps, and `python -I scripts/pick_tests.py --base <PR base> --run --slot <slot>` green locally (section
    "Local tests"; paste its selected and SKIPPED lists); PLAN §5 rules for `sf_sim` kept; a new rule
    written down in `docs/rules/`. (Since WP0.10 the full suite is CI's job, not the laptop's.)
11. **Time split.** Minutes spent on (a) cargo build/test/clippy/fmt/scenario runs, (b) waiting
    for CI, (c) the rest. Take them from `date` stamps before and after every cargo run and from
    the CI check times, not from an estimate.
12. **Presentation data in RON too (PLAN §5 rule 6).** Rule 6 already puts game data in RON;
    this line makes clear it includes presentation data. Every number, colour, size, threshold or
    model/file name that tunes what the player sees lives in a RON file, checked when it loads
    and pinned by a test, not as a constant in Rust. Only a true engine constant may stay in
    code, with a comment saying why. (Added 27-10-2026: three of five PRs that day were sent
    back for this.)
13. **Tests call the production code.** A test of a mapping or wiring (snapshot to picture,
    input to command, event to effect) calls the same function the game uses; it never
    re-implements that logic. Show that a mutation in the game's own path makes a test fail.
14. **Numbers pinned.** Every number or enum value that enters the checksum or a data file is
    pinned by a test, so a renumbering or a changed value fails it. For a value that only enters
    the checksum (an enum discriminant, a command tag), the test states the value as a literal.
    For a value from a data file, the test loads the shipped RON and compares it with literals
    (and, where code maps data numbers to sim numbers, checks both sides of that mapping).

## Local tests (WP0.10, test tiers)

Run every cargo command as `scripts/cargo-slot.sh <slot> ...` with the slot the brief gives (a or b; max two laptop builders plus one non-loading reviewer/CI-only slot), `-j 2`,
no `--config` flags (the dev profile in `Cargo.toml` already has them since WP0.11; extra flags make a slot
rebuild everything). Per WP: `cargo fmt -p <touched crates> -- --check`,
`cargo clippy -p <touched crates and their reverse deps> --all-targets -- -D warnings`, then
`python -I scripts/pick_tests.py --base <PR base> --run --slot <slot>` plus `--also <crate>/<target>` for every
GPU or long test the brief names or the WP's look depends on. When the picker prints "WARNING: render inputs
changed", either add `--also` for the WP's look targets or write one sentence in the PR body saying why none.
`--run` starts cargo itself in the slot's target directory (same guard as `scripts/cargo-slot.sh`). Paste the
picker's selected and SKIPPED lists in the PR body. Never run `cargo test --workspace`, a whole crate's GPU or long tier, or sf_headless
`save_economy`/`save_game`, unless the brief asks or the picker selects them (it does when their own sources
or a file they read changed, e.g. `ci.yml` for those two): CI runs them on every PR (Linux) and every join/main push
(Linux and Windows), and the orchestrator checks those runs in batch. Run the GPU tests with
`SF_TEST_GPU=hardware` (WP0.11, the local default for gpu-tier runs); a GPU failure there is re-run alone without
it before it counts, and a hardware-only failure is listed in the PR body under "Hardware-only differences" as
test name, both adapter lines (`adapter: ...` with and without the variable) and the failing metric, never
"fixed" by changing a threshold, golden or assertion. PR pictures (`SF_SAVE_SHOTS`), `SF_SAVE_BACKGROUND` and
any threshold measurement are made WITHOUT `SF_TEST_GPU` (software adapter). A failure in a `timing`-flagged test on a busy laptop is re-run alone once before it counts. A change
to `sf_sim`, `sf_math`, `sf_bridge` or scenario data also runs the release scenarios the brief names with
`--expect`. A new test target gets its row in `scripts/test-tiers.tsv` (`python -I scripts/pick_tests.py
--check` prints the suggested row; CI lint fails without it).
