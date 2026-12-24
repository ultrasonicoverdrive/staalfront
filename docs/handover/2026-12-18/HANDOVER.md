# Hand-over, Staalfront look-v2 programme

Last update: 24-12-2026. Written so a new chat can carry on without the old
one. Read sections 1 to 3, then start on section 2. The plans, checks and
research are in [`notes/`](notes/); section 9 says which file is which.
Where a note and the code differ, the code wins.

## 1. State

- **Everything built so far is in `main`, PR by PR.** No join branch is in
  use any more.
- **Merged since 20-12-2026:** WP1.17 look hot reload; WP11.11q0 particle
  curves; WP11.11j0 terrain weights (#280); WP11.11j1 terrain splat (#284);
  WP1.18 gizmos (#285); WP0.113 picker and slot speed (#282); WP0.109 final-review fixes (all but A3, the dust disc on
  slopes); WP11.11j2 grass tufts (#288); WP0.114 A test groups in CI (#287);
  WP5.7 force fire inside the minimum range (#289); WP4.2b a route search
  always ends (#291); WP0.114d CI package install (#290); WP11.11j2b tuft
  look (#292); WP0.114c renderer start (#293); WP11.11j1b cracked-earth
  colour (#295); WP13.3c saves keep their order (#296); WP0.114b shared test
  fixtures (#298); WP11.11l2 small-arms glow (#299); WP11.17i HUD deck,
  first part (#294); WP0.114f part 1 shorter CI jobs (#300);
  WP11.11k3a haze colour by day (#304); WP0.114e models decoded once (#303);
  WP11.17i-2 HUD, second part (#307); WP11.11j4a orange ore ground (#305);
  WP11.17m-1 the 2026 HUD, first part (#311); WP11.13a the new riflemen (#308);
  WP0.114f part 2 the Windows `game-gpu` group in three (#312); WP11.12h
  harvester load (#313); WP11.13c riflemen that jog, fire and fall (#315);
  WP11.18a and b light and haze (#316); WP0.117 faster builds of `sf_game`
  (#317); WP0.114g `terrain_readability` in seconds (#318); WP11.17m-2 the HUD
  in steel, G1 and G2 (#319); WP11.18c1 broken ground (#320); WP11.17m-3 the
  radar map (#321); WP11.17m-4 painted cards and tile states (#322); WP11.18c3
  soil, road and rock (#323).
- **Open PRs:** `gh pr list --state open`. On 24-12-2026 three are being
  built: 11.13b-1 rocket trooper, engineer and scout (`wp/11.13b-1-roles`);
  11.18c2 ground that shows it is used (`wp/11.18c2-ground-in-use`); HUD G6,
  icons and command buttons (`wp/11.17m-5-commands`, written, not built yet).
  Ask the running session before starting one of them again.
- **`docs/progress.md`:** builders leave it alone and put a "Progress note" in
  the PR text; the orchestrator adds the notes in one docs PR. Two PRs at once
  always conflict there, and each conflict costs a round of CI.
- **Write first, build later:** when both laptop slots are taken, a builder
  writes and commits without cargo and builds when a slot comes free.
- **CI on `main`:** read the newest run before any merge; it was green for
  #312, Windows included. The tests of the Windows `game-gpu` group take
  between 436 s and 1360 s from run to run: the runners differ that much. #312
  cut the group in three and prints the processor of each runner; compare the
  next runs of `main`.
- **Not built yet:** Veyran structures, neutral objects, infantry 11.13b, the
  fx atlas 11.12s, the later HUD and menu packages, the rules packages
  (cancel construction, refusal feedback, storage 4000, economy probe,
  guards).

## 2. Assignment: what to build next, in this order

The owner's order: picture first, and speed of work above all. Each row is
one work package, branch from `origin/main`, PR against `main`, with the
cycle of section 5.

| # | WP and branch | What | Hours | Seen in the game? | Plan |
|---|---|---|---|---|---|
| 1 | The PRs and builds of section 1 | Finish, review, merge | | **Yes** (soldiers, HUD) | in each PR |
| 2 | WP11.11j4a `wp/11.11j4a-ore-ground` | **Done, #305.** Warm orange, dense, broken stone; the plan's blue-grey was rejected by the owner and no longer counts. Crystals, harvester load, minimap and dust follow the same orange. Left over: item 5 of the list below | 5 | **Yes** | `notes/buildplan-11.11j4-and-11.11l2.md`, part a |
| 3 | WP0.114f part 2 | **Done, #312 and #318** | 2 | No: faster PRs | `buildplan-0.114f-ci-job-times.md`, steps 6 and 7 |
| 4 | WP11.11k3b `wp/11.11k3b-haze-rim` | A narrow clear rim round a unit in place of the wide clear disc; **Replaced by 11.18b**, item 3 of the list below | 16 | **Yes** | `buildplan-11.11k3-haze-rim.md`, steps 3 to 7 |
| 5 | WP11.11j2c `wp/11.11j2c-tuft-atlas` | Sixteen grass shapes in place of eight near-equal ones; tufts in clumps with bare gaps | 14 | **Yes**: grassland no longer reads as rows of equal cards | `notes/buildplan-11.11j2c-and-11.11j1b.md`, plan 1 |
| 6 | WP1.19 `wp/1.19-gpu-spans` | Named GPU time spans, a 120-frame store, one F1 table of GPU spans and CPU laps | 6 | No: a tool | `notes/buildplan-1.17-1.18-1.19.md`, with the corrections in part 2 of `notes/buildplan-11.11j2-and-1.19-check.md` |

**Order since 23-12-2026: everything to a 2026 look first** (owner). Engine
work the look needs may be done without asking; no rain or storm yet. The
audit with all packages, acceptance and budget is
`notes/buildplan-11.18-look-2026.md`. Where the table above, section 3 or a
plan says otherwise, this list counts:

1. Orange ore (#305) and the 2026 HUD, first part (#311): done. The rest of
   the HUD goes on in worn steel, with a radar map, icons and command buttons:
   `notes/buildplan-11.17m-2-hud-steel.md`, packages G1 to G8; G1 and G2
   done (#319), G5 (#321), G3 with G4 (#322); then G6, G7 with G8. The split of
   `sf_game` in `notes/buildplan-0.117-split-sf-game.md` was measured and
   dropped: one derived function was the cost, and #317 took it out (an edit
   of `hud.rs` builds in 26 s, was 96).
2. Riflemen, #308: done.
3. **11.18b haze only far away (no more green discs), then 11.18a light, tone
   curve and grade,** together in one PR:
   `notes/buildplan-11.18ab-light-haze.md`. They replace row 4 of the table
   (k3b). Done, #316. Open: in `low_dusk` shaded rock is navy blue
   (`docs/rules/grade_look.md`); solve it before a mission uses that look.
   Nobody has watched the ground shadow with a moving camera. `clear_day`
   costs about 0.25 ms more than `day` on a full screen of grass.
4. WP11.13c, riflemen that jog, fire and fall, `wp/11.13c-infantry-rig`:
   done, #315. Left for small packages: a man who dies in a frame of more than
   one tick vanishes without falling (`SimSnapshot::deaths` holds the last tick
   only; make it a queue, as `drain_fx` does); more than one fall, a stronger
   kick and a blend between clips (11.13d), for all roles together.
5. Harvesters that fill with ore, `wp/11.12h-harvester-load`: done, #313;
   plan `notes/buildplan-11.11j4a-round2-and-harvester-load.md`,
   part 3. In the same PR two look points from the review of #305, both small
   shader changes in `eval_ore` (`terrain.wgsl`):
   - The heaps lie in short horizontal rows. Turn the tile for odd `k`: swap
     the axes of the sample position, of both gradients and of the normal.
   - The patch seams cut stones. In `lean`: height factor 1.5 to 4, bias 1.15
     to 1.0.
   - With it: skip the two edge noises mid-field (`inside < 1.0`); correct the
     lines that say no stone is cut (`terrain.wgsl`, `docs/rules/terrain.md`);
     add `stone_color` to the neon test with its own limit and reason; say in
     the rules that `--splat off` keeps the new minimap colours. Shimmer at
     zoom 0.3 has only 3 % room in CI.
   - For j4b: middle-sized stones fewer and larger, and a test that holds
     `SplatSet::ore_texels` to the picture of the shader.
6. 11.18c ground dressing, plan `notes/buildplan-11.18c-ground.md`, packages
   one after the other: c1 done (#320), c3 with a new soil tile done (#323),
   then c2, c4, c5. A full screen of grass costs 1.9 ms now: the rest may add little. Roads, ragged aprons, no flat sheets, no round
   brown and yellow patches (they show more once 11.18b is in), and mud,
   tyre tracks, puddles as wet ground, rubble. Then the ore crystals j4b, with
   a light warm glow on the big crystals only (owner).
7. WP11.13b, the nine other soldier roles, `notes/buildplan-11.13b-infantry-roles.md`,
   then the crew of the heavy gun team as a package of its own. **Every
   soldier role must move** (owner), so the line "stays as it is" in that plan
   no longer counts.
8. 11.14g props on the match maps; 11.18d wind on the loose parts of
   buildings (owner's wish: flags, tarps, cables, antennas; walls stay stiff).
9. 11.12s with 11.11q1, then 11.11q2 effects; 11.12n wrecks; 11.11n2 water;
   11.11r1 local lights; 11.18e sharpness; the menu backdrop.
10. Row 6 (1.19) where a slot is free; 1.19 before the effects. Row 5 (j2c) is put off.

Rows 2 to 5 all touch `terrain_readability.rs` or the terrain and
haze pins: one after the other.

## 3. Queue after the assignment

In order; reorder only with the owner.

1. **Grass in motion.** Nobody has watched the tufts with a moving camera;
   shimmer and turning are pinned by tests only. Look at it once in the game.
2. **Rules packages**, plan `notes/buildplan-rules-A-H.md`: E 15.2b
   economy probe; G 0.15 guards; C 11.2e refusal feedback; B 6.12 cancel
   construction (alone; touches `sf_sim`; `Command::CancelStructure`,
   checksum tag 19, save tag 18); D 15.2a storage 4000 and defence cutoff
   700 (old saves and replays are then refused; it also switches on the
   ignored earn test of WP0.14).
3. **Infantry 11.13.** First package: `notes/buildplan-11.13a-infantry-first-cut.md`,
   which also gives the new order of the packages. 11.13a was started on
   23-12-2026, ahead of the rules packages, because the owner puts the
   picture first; 11.13c and 11.13b follow in the order of section 2. The
   packages after those keep their place in this queue. Behind it: plan
   `notes/infantry-11.13-plan.md`, amended by
   `notes/ideas-fyrox.md` §1: 11.13d is a stateless cross-fade that can be
   interrupted, a transition table with a "via" clip in `anim_look.ron`,
   dual-quaternion rows, upper-body mixes baked offline in 11.13e, no
   runtime mask; clip marks as 11.13h after 11.13f. The new soldiers need a
   `muzzle` node: without it the rifle flash starts at shin height. Includes the olive
   camo on `veyran_scout.glb`.
4. **Content that needs the Rust generators:** Veyran structures
   (`notes/structures-11.12l-plan.md`, `structures-build-sheets.md`); l7
   (flag in full team colour); neutral objects
   (`notes/neutral-objects-plan.md`); fx atlas 11.12s
   (`notes/content-11.12r-s-plan.md`); radar and ore silo images back to
   1024 with the VRAM ledger X2.
5. **Engine, later:** WP1.21 buffer viewer; WP1.22 split `renderer.rs` by
   feature (only when no other engine package runs; all GPU goldens
   bit-identical); texture and model hot reload; WP11.11u `cull_px` and
   per-model `lod_px` (after a bench shows props matter); j3, q1, n2, r
   (`notes/article-engine-check.md`); X1 readability sum
   (`notes/improvement-plan.md`); `wp/0.13b-picker-lexer`.
6. **HUD, second part:** done (#307), nothing left here.
7. **HUD and menu:** packages b, c, d, e, 10.5b-1, f; j and the HUD half of
   k are replaced by WP11.17m (section 2), k's alerts and sound stay
   (`notes/hud-plan.md`, `notes/menu-plan.md`).
8. One picture of a whole Meridian base with everything together.

## 4. Known open points

- The rifle flash of #299 was never seen in play: the pictures ran too slowly
  to catch it. Look once at zoom 0.30 with 30 frames a second or more. Too
  weak: `flash_bullet.size_m` 0.5 to 0.6.
- The dust disc on slopes (final review A3) is still open.
- The heavy tank on pure mud is at dE 1.5 to 3.4 and no test measures a body
  on mud. Small today (a band at water), urgent once vehicles wear the ground
  to mud (WP11.11j3).
- Close to the ground a patch of too green grass shows as a round island on
  dry land (seen in the pictures of #292); look again after #320.
- The farthest tuft tone is at dE 7.87 of 8 and the shimmer test at 1.16 of
  1.2. When a change turns one red, lower `vary_light` or `mip_bias`; do not
  raise the limit.
- Route search (#291): the `Replan` branch after an empty cut in
  `path/job.rs` cannot be reached; no test saves and restores a search in
  flight from a dip; the map that ran for ever (1 in 6,000) was not run
  again.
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
- Before #300 the slowest CI job on `main` was `test (windows-latest,
  game-tests)`, up to 35 min; on PRs the lint and test jobs run on Linux only
  (10 to 15 min). A PR starts 16 jobs, `main` 30, and about 20 run at once:
  weigh that before adding a group.
- Left from the review of #300 for part 2: `check_ci_groups.py` accepts
  `shell: bash {0}` (no pipefail) and does not pin the `os` line of `test`;
  say where a builder adds a `[[test]]` that a new sf_game program must be
  named in `ci.yml`.
- AI waves leave in a straggle since the wide bodies (1 to 9 cells);
  accepted, but no tuning package is planned yet (B3).
- A shipyard whose exit is not on water is accepted; no test checks that a
  vessel ends up on water.
- Repo size: the tree grew by about 290 MB, 183 MB of it screenshots. Use
  JPG for new pictures. Ask the owner before any history rewrite of `main`.

## 5. How the work is done

**Models** (owner, 22-12-2026; the first build changed on 23-12-2026). **This table counts over `CLAUDE.md`,
`PLAN.md` §12, `docs/conventions.md`, the agent files and the plans in
`notes/`**, which still name older models and efforts; `CLAUDE.md`,
`docs/conventions.md` and the agent files are changed only after the owner has
read the diff. Infantry
11.13 follows this table too, after #308 (owner, 23-12-2026). Packages marked
[xhigh] are no exception either.

| Work | Agent and model |
|---|---|
| First build | Opus 5.6, effort low, told to follow `.claude/agents/bouwer-sonnet.md` |
| Simple work: texts, pinned numbers, pictures | Sonnet, effort low |
| Fix round | Opus 5.6 on the same branch: effort low for small points, medium for hard ones |
| Build plan | `onderzoeker` with `model: fable`, effort low, only for new or hard engine work |
| Sweep before the first review | The same, only for a large or risky PR; the orchestrator decides |
| Review gate | Opus 5.6, effort high for engine and look, medium for small work; told to follow `.claude/agents/reviewer.md`; reads only, posts the verdict on the PR |
| Third agent, no laptop | Only when a builder waits for its result |

**As fast and as cheap as possible** (owner, 23-12-2026). One check instead of
two; small packages, each with a fresh agent and a short brief; related work in
one PR, so one CI run and one review. An agent that runs for hours reads its
own history again at every step: rather stop it and start a fresh one on the
branch. When the usage limit is near, let builders commit after every step.

**Cycle per package.** Plan if needed, build, sweep if large or risky, review
gate, fix round if asked, merge when CI is green. The reviewer's small text
points may be closed by the orchestrator.

**Look check 2026** (owner, 23-12-2026). The review of every PR that changes
what the player sees also judges whether it looks dated against what is
possible in 2026. The reviewer opens the pictures and gives one word,
"modern", "mixed" or "dated", then the points that make it dated in order of
weight, each with a buildable fix: material, light and depth; sharpness and
size; use of space; icons against bare words; motion and feedback; whether it
matches the world around it. "Dated" blocks the merge, unless a package that
fixes it is already in the queue. The yardstick is a current RTS in the mood
of Company of Heroes 3, as far as our own engine carries it at 60 fps;
nothing is copied. Builders and plans use the same yardstick.

**Speed first.** Builders run only the tests of what they change, open the
PR early and do not wait for CI; CI runs the rest. No wide picker run on the
laptop. Every package looks at the run time of its own tests.

**Limits.** At most 2 builders on the laptop (cargo slots a and b) plus 1
agent that does not load the laptop. A push to a branch cancels that
branch's running CI, and a merge to `main` cancels the run of `main`: read
the run of `main` first, then merge.

**Builder commands** (never `cargo test --workspace` or a bare
`cargo test` locally):

```
python -I scripts/cargo_slot.py <a|b> fmt -p <crates> -- --check
python -I scripts/cargo_slot.py <a|b> clippy -p <crates> --all-targets -- -D warnings
python -I scripts/cargo_slot.py <a|b> test -p <crate> --test <target> <filter>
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
- Never keep a headless renderer in a `static`: it holds the only device slot
  of the process and every other GPU test hangs. No output for 5 minutes is a
  hang; look for the cause.
- For look work, stop the builder at the first pictures of the real game; when
  the look is accepted, a fresh builder does tests, costs and PR. That saves
  the heavy tests of rejected looks and keeps the agent's history short.
- When a build or a test is slow, first let someone measure where the time
  goes: twice (#317, #318) one small spot was the cause.
- Give each agent its own scratch folder; two builders once overwrote each
  other's PR text.
- A new CI scenario also needs a line in
  `tools/sf_headless/tests/save_game.rs`.
- `docs/progress.md` conflicts on nearly every merge: keep both sides.
- Commit trailers name the model that ran. PR bodies end with the Claude
  Code line.

PR by PR into `main`, each with the review gate; no join branch.

## 6. Standing decisions

**Look.** Company of Heroes leads, with a Command & Conquer flavour. Muted
team colour. Light per mission. Prone is a real rule. Grain and vignette
on. The Rust painter stays; no Blender pipeline. No aircraft.
Vehicle team share top-down 10–18 % at LOD0; panels at most 1.2 m.
Structures: team share band (50,150) permille; factory barrel-vault roofs;
barracks two plank huts; about 25 texels/m; images 1024 for footprints 2x2
and smaller, 2048 otherwise, with a VRAM budget. Ore, crystals and
harvester load warm orange (owner, 23-12-2026; blue-grey was rejected).
Everything to a 2026 look before new features; all soldier roles move.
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

- The seven proposed `CLAUDE.md` and agent-file changes (closed PR #271).
- Hotkey letters.
- 20 asset files without a licence line (motion-comic images, briefing
  voices): where they came from (WP0.15).
- Antivirus exclusions for the build folders; old CI caches.

## 9. Where things are

**In `notes/`.**

| Kind | Files |
|---|---|
| Build plans with work left | `buildplan-11.13a-infantry-first-cut.md`, `buildplan-11.13b-infantry-roles.md`, `buildplan-11.17m-hud-2026.md`, `buildplan-11.17m-2-hud-steel.md`, `buildplan-11.18-look-2026.md`, `buildplan-11.18ab-light-haze.md`, `buildplan-11.18c-ground.md`, `buildplan-1.17-1.18-1.19.md` (1.19), `buildplan-rules-A-H.md`, `buildplan-11.11j2c-and-11.11j1b.md` (plan 1), `buildplan-11.11j4-and-11.11l2.md`, `buildplan-11.11j4a-round2-and-harvester-load.md` (part 3, the harvester shows its load), `buildplan-11.17g-i.md` (second part of i), `buildplan-0.114f-ci-job-times.md` (part 2) |
| Build plans that are done | `buildplan-11.13c-infantry-rig.md`, `buildplan-0.117-split-sf-game.md` (measured, not carried out), `buildplan-0.114-test-speed.md`, `buildplan-0.114e-runner-model-cache.md`, `buildplan-11.11q0-11.11j0.md`, `buildplan-11.11j2-and-1.19-check.md` (its part 2 still counts for 1.19), `buildplan-11.11j2b-tuft-look.md`, `buildplan-4.2b-dead-end-leg.md`, `buildplan-5.7-force-fire-step-back.md` |
| Research | `ideas-bevy.md`, `ideas-fyrox.md`, `article-engine-check.md`, `proposal-working-methods.md` |
| Programme plans | `look-v2-plan.md`, `engine-upgrades-plan.md`, `rebuild-and-destruction-plan.md`, `structures-11.12l-plan.md`, `structures-build-sheets.md`, `infantry-11.13-plan.md`, `neutral-objects-plan.md`, `content-11.12r-s-plan.md`, `hud-plan.md`, `menu-plan.md`, `improvement-plan.md`, `test-speed-design.md` |
| Final review | `final-review-A.md`, `final-review-B.md`, `final-review-C.md` |
| History: sweeps, fix plans, re-sweeps of merged packages | `buildplan-11.11k3-haze-rim.md` (k3b, replaced by 11.18b), `sweep-*.md`, `fixplan-*.md`, `resweep-*.md`, `integration-check.md`, `open-items.md` and the rest |

**Outside the repo, on the owner's laptop.** Concept pictures and the
Barlow Condensed fonts; ask the owner where. Reference only. SemiBold is already
in the repo under `assets/fonts/`. The owner's decisions are also kept in
Claude Code's memory files for this project; sections 5 to 7 repeat them.

## 10. First steps for a new chat

1. Read `CLAUDE.md`, `PLAN.md` §1 and §5, and this file.
2. `git fetch origin`; `gh pr list --state open`;
   `gh run list --branch main --limit 1`.
3. Finish the open PRs, then go on with section 2 in order.
4. Each package follows the cycle of section 5.
5. Tell the owner in Dutch what changed, with pictures you looked at
   first.
6. Keep this file current: update sections 1 to 4 after each merge.
