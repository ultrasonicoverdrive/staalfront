# Hand-over, Staalfront look-v2 programme

Last update: 20-12-2026. Written so a new chat can carry on without the old
one. Read sections 1 to 3, then start on section 2. The plans, checks and
research are in [`notes/`](notes/); section 9 says which file is which.
Where a note and the code differ, the code wins.

## 1. State

- **Everything built so far is in `main`.** The look-v2 join went in as
  merge commit `f9876e36` (PR #276, 19-12-2026), after a final review on
  Opus high by three readers (no code blocker) and CI green on Linux and
  Windows.
- **No work-package PR is open.** The old stacked PRs are closed; their
  branches still exist on origin. `join/look-v2` equals `main` at
  `f9876e36` and is no longer used.
- **Nothing is running.** No builder, no reviewer.
- **In `main`:** engine upgrades (grade, light, sun shadows, MSAA, decals,
  soft smoke, foliage, normal maps, part animation, SSAO, haze, bloom, haze
  mask, dust trails); the Rust texture painter and v6 vehicles; Meridian
  structures; destructible props (sim, crushing, save format 8, force
  fire); terrain tiles and tufts (assets only, not yet drawn); the UI skin,
  build pictures and the HUD in one draw; test tiers, shared test binaries,
  CI without fail-fast; playable invariants on shipped data.
- **Not built yet:** terrain blending (j1), tufts (j2), Veyran structures,
  neutral objects, infantry 11.13, the fx atlas 11.12s, the HUD deck
  11.17i and the later HUD and menu packages, the rules packages
  (cancel construction, refusal feedback, storage 4000, economy probe,
  guards).

## 2. Assignment: what to build next, in this order

The owner's order (20-12): picture first. Each row is one work package,
built on Opus medium by its plan, branch from `origin/main`, PR against
`main`, with the cycle of section 5. The decisions in each plan's "Risks
and decisions" table are taken as the plan recommends, unless a row below
says otherwise.

| # | WP and branch | What | Hours | Seen in the game? | Plan |
|---|---|---|---|---|---|
| 1 | WP1.17 `wp/1.17-look-hot-reload` | Debug builds reload 10 look files while the game runs (grade, light, haze, bloom, AO, smoke, decal, surface, foliage, shadow, plus the dust block of `effects.ron`); the other 12 look files print "restart needed"; sim data is never reloaded; no watcher under `--shots` or `--bench`; a test pins the shader poll | 6 | Indirectly: tuning goes from minutes to seconds | `notes/buildplan-1.17-1.18-1.19.md` |
| 2 | WP11.11q0 `wp/11.11q0-particle-curves` | Optional alpha and size curves per effect; plateau A on `dust_trail` (road trail from about 0.49 to 0.74 mean opacity, the 0.6 cap unchanged); smoke puffs sorted back to front | 6 | **Yes**: clear dust trails, smoke columns overlap correctly | `notes/buildplan-11.11q0-11.11j0.md` |
| 3 | WP11.11j0 `wp/11.11j0-terrain-weights` | CPU generator in `sf_data` of an RGBA8 weight mask (1 texel per metre) for the grass sublayers, from slope, roads, water, ore and seeded integer noise; bytes pinned per map; not yet called by the game | 4.5 | Not by itself; it is the input of row 4 | `notes/buildplan-11.11q0-11.11j0.md` |
| 4 | WP11.11j1 `wp/11.11j1-terrain-splat` | The terrain shader reads the j0 mask and height-blends the five 512 px sublayers, also at borders between terrain types | plan first | **Yes, the largest step**: ground goes from tiles with regular borders to continuous land | No build plan yet. Have a Fable low planner write one from `notes/engine-upgrades-plan.md` (j1 part), `notes/ideas-fyrox.md` §2 and section 12 of the j0 plan |
| 5 | WP1.18 `wp/1.18-gizmos` | World-space debug lines; six F1 toggles (weapon range, footprints, body radius, haze islands, sun-shadow fit, terrain tiles), off by default | 7 | No: a tool for the open engine points | `notes/buildplan-1.17-1.18-1.19.md` |
| 6 | WP1.19 `wp/1.19-gpu-spans` | Named GPU time spans, a 120-frame store, one F1 table of GPU spans and CPU laps | 6 | No: a tool | `notes/buildplan-1.17-1.18-1.19.md` |

**What may run at the same time.** Rows 1, 2, 5 and 6 share
`renderer.rs`, `runner.rs`, `fx.rs` or `debug_ui.rs`: build them one after
the other, each on top of the merged one before. Row 3 touches only
`sf_data` and may run on the second laptop slot beside row 1 or 2. Row 4
starts when rows 2 and 3 are merged.

**Corrections the plans made to the research** (the plans are right):
- Shader hot reload is **not** dead in the game. The poll runs every frame
  in `Renderer::render_with`. What is missing is a test and the
  `--shots`/`--bench` guard; WP1.17 adds both. Do not write "fixes a dead
  poll" in the PR.
- There are 22 look files, not about 10.
- Gizmos need no new snapshot field; the body size is already there.
- There is no dust golden picture; no picture pin moves in q0.
- Shipped maps are flat, so j0 gives no stone on them.

## 3. Queue after the assignment

In order; reorder only with the owner.

1. **Follow-ups of the final review**, one small PR
   `wp/0.109-final-review-fixes`. All are `should` or `nit`:
   A2 GPU test of the split hazed draw; A3 dust disc on slopes; A4 rename
   two readability tests that compute at haze 0; A5 `BloomGpu::new`
   refuses `levels < 2`; A6 `msaa_supported` checks the mask format;
   B2 test that scan radius covers contact distance; B5 force fire inside
   minimum range; B6 an ignored `save_props` test runs nowhere;
   C4 `PLAN.md` lines on WP0.14 and WP11.17, add 11.17g and
   `sf_terrain_gen`; C6, C7 `sf_ui` docs; C9 theme loader accepts
   `min_text_px` 10; C10 rule index. Reports: `notes/final-review-A.md`,
   `-B.md`, `-C.md`.
2. **11.11j2 tufts**: scatter by the leading layer of the j0 mask, fade by
   distance (`notes/resweep-268-fix1.md` point 7).
3. **11.17i HUD deck** `wp/11.17i-hud-deck` (14 h), plan
   `notes/buildplan-11.17g-i.md`. Carry-over: the loader box-filters from
   the 240x176 master to the exact well size and draws 1:1; the progress
   bar must not cover the role glyph; a 60 px tile has no room for the
   name (choose: tooltips, or the name elsewhere); extend the generator
   source pin when the filter moves to `sf_data::pictures`.
4. **Rules packages**, plan `notes/buildplan-rules-A-H.md`: E 15.2b
   economy probe; G 0.15 guards; C 11.2e refusal feedback; B 6.12 cancel
   construction (alone; touches `sf_sim`; `Command::CancelStructure`,
   checksum tag 19, save tag 18); D 15.2a storage 4000 and defence cutoff
   700 (old saves and replays are then refused; it also switches on the
   ignored earn test of WP0.14).
5. **Infantry 11.13**, plan `notes/infantry-11.13-plan.md`, amended by
   `notes/ideas-fyrox.md` §1: 11.13d is a stateless cross-fade that can be
   interrupted, a transition table with a "via" clip in `anim_look.ron`,
   dual-quaternion rows, upper-body mixes baked offline in 11.13e, no
   runtime mask; clip marks as 11.13h after 11.13f. Includes the olive
   camo on `veyran_scout.glb`.
6. **Content that needs the Rust generators:** Veyran structures
   (`notes/structures-11.12l-plan.md`, `structures-build-sheets.md`); l7
   (flag in full team colour); neutral objects
   (`notes/neutral-objects-plan.md`); fx atlas 11.12s
   (`notes/content-11.12r-s-plan.md`); radar and ore silo images back to
   1024 with the VRAM ledger X2.
7. **Engine, later:** WP1.21 buffer viewer; WP1.22 split `renderer.rs` by
   feature (only when no other engine package runs; all GPU goldens
   bit-identical); texture and model hot reload; WP11.11u `cull_px` and
   per-model `lod_px` (after a bench shows props matter); j3, q1, n2, r
   (`notes/article-engine-check.md`); X1 readability sum
   (`notes/improvement-plan.md`); `wp/0.13b-picker-lexer`.
8. **HUD and menu:** packages b, c, j, d, k, e, 10.5b-1, f
   (`notes/hud-plan.md`, `notes/menu-plan.md`).
9. One picture of a whole Meridian base with everything together.

## 4. Known open points

- A dark unhazed blot shows round a far unit. Islands are not depth
  tested (final review A7). Ideas: shift the island up the screen by
  height/tan(pitch), or weaken haze near units. WP1.18 makes it visible.
- Faint dust trail: WP11.11q0 addresses it. Raise the 0.6 cap only if the
  picture still asks for it.
- No test checks the "within 128 px of a glow" readability tier.
- The yellow stripe on a dusty road at dusk is under its limit (23.11
  against 30); denser dust shows it more often (X1).
- Build pictures: pin the runner call `set_sidebar_pictures`; centring
  measure above the glyph rows with the limit back at 1 px; harvester
  contrast up and the floor back at 3.00; heavy gun team picture; smaller
  or dimmer glyph disc.
- UI skin: steel does not read as steel; the disabled mark on small plates
  is a stub.
- Four `sf_game` tests fail only when two builders run at once
  (`runner::last_match_tests`, `quick_save_tests`, `replay_tests`,
  `save_tests::a_damaged_or_unknown_host_section_is_refused`); each passes
  alone. Likely shared temp folders. Belongs in WP0.15.
- AI waves leave in a straggle since the wide bodies (1 to 9 cells);
  accepted, but no tuning package is planned yet (B3).
- A shipyard whose exit is not on water is accepted; no test checks that a
  vessel ends up on water.
- Repo size: the tree grew by about 290 MB, 183 MB of it screenshots. Use
  JPG for new pictures. Ask the owner before any history rewrite of `main`.

## 5. How the work is done

**Models.**

| Work | Agent and model |
|---|---|
| Every build and every fix round | `bouwer-sonnet` or `bouwer-opus-low` with `model: opus`, effort medium |
| Every plan, sweep, outcome check, fix plan, research | `onderzoeker` with `model: fable`, effort low |
| Review gate before a merge into `main` | `reviewer` |
| Final review of a large batch | `reviewer` with `model: opus`, effort high |

**Cycle per package.** Build by the plan. Fable low checks the outcome and
writes a fix plan. Fix round by that plan. Fable low re-sweep. Review gate.
Merge when CI is green on Linux and Windows.

**Limits.** At most 2 builders on the laptop (cargo slots a and b) plus 1
agent that does not load the laptop. Builders do not wait for CI. Do not
poll CI; read it when an agent reports. A push to a branch cancels that
branch's running CI.

**Builder commands** (never `cargo test --workspace` or a bare
`cargo test` locally):

```
scripts/cargo-slot.sh <a|b> fmt -p <crates> -- --check
scripts/cargo-slot.sh <a|b> clippy -j 2 -p <crates and reverse deps> --all-targets -- -D warnings
python -I scripts/pick_tests.py --base origin/main --run --slot <a|b> [--also <crate>/<target>]
python -I scripts/pick_tests.py --check
```

`SF_TEST_GPU=hardware` for local GPU runs; PR pictures and threshold
measurements without it.

**Practical points learned.**
- The `onderzoeker` agent does not write files. Ask for the full report as
  its answer and save it next to the plans.
- A builder may be refused by the Write tool in a worktree that is not its
  own; it then edits through the shell and says so.
- Tell each builder which existing worktree to use, or to branch in a new
  one from `origin/main`; give it a cargo slot.
- Look at every picture before showing it to the owner.
- Commit trailers name the model that ran. PR bodies end with the Claude
  Code line.

**Open with the owner on process:** whether the next batch collects in a
new join branch (review as late as possible, as look-v2 did) or goes PR by
PR into `main`. Until he answers: PR by PR into `main`, each with the
review gate.

## 6. Standing decisions

**Look.** Company of Heroes leads, with a Command & Conquer flavour. Muted
team colour. Light per mission. Prone is a real rule. Grain and vignette
on. The Rust painter stays; no Blender pipeline. No aircraft.
Vehicle team share top-down 10–18 % at LOD0; panels at most 1.2 m.
Structures: team share band (50,150) permille; factory barrel-vault roofs;
barracks two plank huts; about 25 texels/m; images 1024 for footprints 2x2
and smaller, 2048 otherwise, with a VRAM budget. Ore crystals blue-grey.
Buildings are hazed. Terrain tiles 512 px with a 4 m repeat.

**Readability with all veils on.** Body dE 12 on the unit's island, 10.5
on the island's fade ring and far ground, no limit within 128 px of a glow.

**Destruction.** Trees, hedges, fences, walls, sandbags, houses and
neutral structures can be destroyed; rocks, cliffs and tank traps cannot.
Ctrl is force fire.

**HUD.** Low three-block deck; 16:9 frame on ultrawide with a setting;
muted health and selection colours with shape marks; display face Barlow
Condensed (SIL OFL); UI sounds from `tools/sf_sound_gen`; 12 px text
floor; the whole UI in one draw call from a 1024 atlas.

**Game rules (18-12).** A structure under construction can be cancelled
with a full refund. A refused queue command gives a message. Refinery
storage 2000 to 4000. Defences switch off only below about 700 permille
power. Ore amount unchanged until the economy probe exists. B8 (language
files) is struck until a translation is wanted.

**Ideas from other engines (20-12).** Bevy and Fyrox are sources of ideas
only; no code copied, no engine switch. Not taken: Bevy's ECS, schedules,
render world, render graph, async asset server; Fyrox's editor, scene
graph, per-layer terrain passes, stateful animation machine, per-system
particle sort. Reasons: `notes/ideas-bevy.md`, `notes/ideas-fyrox.md`.

## 7. Hard rules

- `CLAUDE.md`, `PLAN.md` §1 and §5, `docs/conventions.md`.
- `sf_sim` is deterministic: no floats, no HashMap iteration, no clock, no
  I/O.
- Clean-room (B5): no EA, OpenRA or Relic code, data or assets. Only
  `onderzoeker` and `reviewer` may check single facts against EA/OpenRA
  sources. Reference and concept pictures are never committed.
- One work package per branch `wp/<number>-<name>`, always via PR. No
  force-push and no rebase on shared branches.
- **The repository is public.** Never commit local paths, session ids or
  anything about the owner's machine. PR #275's page still shows a first,
  uncleaned version of these notes; the owner chose to leave that.
- `CLAUDE.md` and `.claude/agents/*` are not edited until the owner has
  read the proposed diff (seven proposals at the end of closed PR #271;
  WP0.107).
- Do not touch `wp/11.7f-1-rifleman-role` until 11.13a is in `main`.
- This project never runs on the home server.
- Talk to the owner in Dutch; the repo is in English.
- Downloads need the owner's yes. Do not change security settings. Do not
  install third-party skills or plugins.

## 8. Open with the owner (none blocks)

- Join branch or PR by PR for the next batch (section 5).
- The seven proposed `CLAUDE.md` and agent-file changes (closed PR #271).
- Hotkey letters.
- 20 asset files without a licence line (motion-comic images, briefing
  voices): where they came from (WP0.15).
- Antivirus exclusions for the build folders; old CI caches.

## 9. Where things are

**In `notes/`.**

| Kind | Files |
|---|---|
| Build plans ready to build | `buildplan-1.17-1.18-1.19.md`, `buildplan-11.11q0-11.11j0.md`, `buildplan-11.17g-i.md` (i part), `buildplan-rules-A-H.md` |
| Research | `ideas-bevy.md`, `ideas-fyrox.md`, `article-engine-check.md`, `proposal-working-methods.md` |
| Programme plans | `look-v2-plan.md`, `engine-upgrades-plan.md`, `rebuild-and-destruction-plan.md`, `structures-11.12l-plan.md`, `structures-build-sheets.md`, `infantry-11.13-plan.md`, `neutral-objects-plan.md`, `content-11.12r-s-plan.md`, `hud-plan.md`, `menu-plan.md`, `improvement-plan.md`, `test-speed-design.md` |
| Final review | `final-review-A.md`, `final-review-B.md`, `final-review-C.md` |
| History: sweeps, fix plans, re-sweeps of merged packages | `sweep-*.md`, `fixplan-*.md`, `resweep-*.md`, `integration-check.md`, `open-items.md` and the rest |

**Outside the repo, on the owner's laptop.** Concept pictures and the
Barlow Condensed fonts are in the folder `staalfront-render` in his user
folder (`concept\`, `fonts\barlow\`). Reference only. SemiBold is already
in the repo under `assets/fonts/`. The owner's decisions are also kept in
Claude Code's memory files for this project; sections 5 to 7 repeat them.

## 10. First steps for a new chat

1. Read `CLAUDE.md`, `PLAN.md` §1 and §5, and this file.
2. `git fetch origin`; `gh pr list --state open`;
   `gh run list --branch main --limit 1`.
3. Start row 1 of section 2 on laptop slot a with its plan; row 3 may
   start on slot b. Have a Fable low planner write the j1 plan meanwhile.
4. After each build: Fable low check, fix round, re-sweep, review gate,
   merge on green.
5. Tell the owner in Dutch what changed, with pictures you looked at
   first.
6. Keep this file current: update sections 1 to 4 after each merge.
