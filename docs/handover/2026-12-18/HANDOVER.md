# Hand-over, look-v2 programme (18-12-2026, updated 19-12 after the merge into main)

Written so a new chat can carry on without the old one. The build plans,
fix plans, sweeps and checks are in [`notes/`](notes/) (54 files, copied as
they were; they are working papers, not rules). Where a note and the code
differ, the code wins.

## 0. Latest state (19-12-2026, morning) — read this first

**Everything built so far is in `main`** (merge commit `f9876e36`, PR #276,
19-12-2026). `join/look-v2` equals `main` at that point. Sections 3 and 4
below describe the night before the merge and are history now; sections 2,
5, 6, 7 and 8 still hold.

- **Final review (Opus high, three readers):** no code blocker. Reports:
  `notes/final-review-A.md` (engine), `-B.md` (sim, data, destruction,
  tests, CI), `-C.md` (content tools, assets, UI, runner, docs). CI on the
  PR was green on Linux and Windows (24 checks).
- **All stacked work-package PRs are closed** (their commits are in
  `main`). Their branches still exist on origin.
- **The repository is public.** Never commit local paths, session ids or
  anything about the owner's machine. PR #275's page still shows the first,
  uncleaned version of these notes; the owner chose to leave that.
- **A push to a branch cancels that branch's running CI.** Do not push to a
  branch while a run you need is going.

### Where to go on

New work branches from `main` again, one work package per branch
`wp/<number>-<name>`, PR against `main`, with the cycle of section 2
(Opus medium builds, Fable low plans and checks, review gate before merge).
The owner's "review as late as possible" applied to the look-v2 join; ask
him once whether the next batch collects in a new join branch or goes PR by
PR into `main`.

1. **Follow-up fixes from the final review** (one small PR,
   `wp/0.109-final-review-fixes`), all `should` or `nit`:
   - A2: a GPU test of the split hazed draw (structure and unit of the same
     mesh in one frame).
   - A3: the dust disc on slopes (lay it on the terrain or add a
     slope-scaled depth bias; add a sloped test map).
   - A4: rename the two readability tests that compute at haze 0.
   - A5, A6: `BloomGpu::new` refuses `levels < 2`; `msaa_supported` checks
     the mask format.
   - B2: a test that the scan radius covers the contact distance for every
     shipped pair. B5: force fire inside minimum range. B6: the ignored
     `save_props` test runs nowhere.
   - C4: `PLAN.md` lines 199 and 615 (WP0.14 and WP11.17 are merged; add
     11.17g; add `sf_terrain_gen` to the tree). C6, C7: `sf_ui` crate doc
     and atlas doc. C9: theme loader accepts `min_text_px` 10. C10: rule
     index in `docs/rules/README.md`.
2. **Repo size** (C3): the tree grew by about 290 MB, 183 MB of it
   screenshots. Use JPG for new pictures; ask the owner before any history
   rewrite of `main`.
3. **11.17i** `wp/11.17i-hud-deck` (14 h), plan `notes/buildplan-11.17g-i.md`
   plus the carry-over points in section 5 item 3.
4. **Rules packages** from `notes/buildplan-rules-A-H.md`: E 15.2b economy
   probe, G 0.15 guards, C 11.2e refusal feedback, B 6.12 cancel
   construction (alone; touches `sf_sim`), D 15.2a storage 4000 and defence
   cutoff 700 (turns on the ignored earn test of WP0.14).
5. **Engine open points** (section 6): the unhazed blot round far units
   (see also A7: islands are not depth tested), the dust alpha cap, the
   128 px glow tier test; X2 VRAM ledger with radar and ore silo back to
   1024 (C5); AI exit spread tuning (B3).
6. Then the rest of section 5 from item 6 on: Veyran structures, neutral
   objects, infantry 11.13, the HUD and menu packages, one picture of a
   whole base.

### Assignment: quick wins from the Bevy and Fyrox research (20-12-2026)

The owner asked for research into ideas from Bevy 0.20.1 and Fyrox 1.0.1
(ideas only, no code copied, no engine switch) and for the quick wins to be
set as an assignment. Full reports: `notes/ideas-bevy.md`,
`notes/ideas-fyrox.md`. **Build these five first, before item 3 below
(11.17i) unless the owner says otherwise.** Each is one work package on
Opus medium, with the usual cycle (Fable low check and fix plan, fix round,
review gate, PR against `main`).

| # | WP and branch | What | Hours | Done when | Plan |
|---|---|---|---|---|---|
| 1 | WP1.17 `wp/1.17-look-hot-reload` | Debug builds reload the look files while the game runs: haze, bloom, AO, smoke, decal, surface, foliage, light (which also pushes haze colours, bloom light, sun shadow and grade), the dust block of `effects.ron`, `anim_look.ron`. One route table in `sf_game`; the grade and light pollers move onto it; a debounce; a refused file keeps the old look and prints the reason. **Also fixes a defect:** the game never calls `poll_shader_reload`, so shader reload is dead in the game. Sim data (`unit_defs`, `weapon_defs`, `sim.ron`, maps) is never reloaded. No watcher under `--shots`, `--bench` or tests | 6 | A test shows every `assets/config/*_look.ron` has a route or a "restart needed" entry; a bad file keeps the old look; sim files are never routed; no watcher under `--shots`; mutation: remove the shader poll call and a test fails; `docs/rules/hot_reload.md` | `ideas-bevy.md` §1, `ideas-fyrox.md` extra 7 |
| 2 | WP11.11q0 `wp/11.11q0-particle-curves` | Optional `alpha_curve` and `size_curve` per effect (up to four linear keys; absent = today's shape, so shipped effects stay bit-identical); a plateau for `dust_trail` so the trail reads without raising the 0.6 cap; one stable back-to-front sort of smoke instances by view depth. Closes two open points of section 6 (faint dust, unsorted smoke) | 6 | Tests: old effects unchanged; near puff over far puff (GPU); equal depth keeps order; mutation: drop the sort. Re-pin `dust_trail` only. A dust picture, looked at | `ideas-fyrox.md` §3, `ideas-bevy.md` §2 (smoke sort) |
| 3 | WP11.11j0 `wp/11.11j0-terrain-weights` | CPU generator of an RGBA8 terrain weight mask (1 texel per metre) from map data: slope, sim terrain type, distance to roads, water and ore, integer seeded noise. No shader, no GPU golden. Input for j1 and j2 | 4–5 | The mask bytes are pinned per test map; rules doc; integer and hash maths only | `ideas-fyrox.md` §2 |
| 4 | WP1.18 `wp/1.18-gizmos` | World-space debug lines: a per-frame buffer and one instanced line pipeline in `sf_render` (in the MSAA and resize rebuild lists); F1 toggles, off by default, never under `--shots`: weapon range, footprints, contact radius, haze islands, sun-shadow fit, culled tiles. Fed from the snapshot and the instancer only, never from `sf_sim` | 7 | CPU test of segments and a ground circle on a slope; GPU test that a line lands on the expected pixel at 1x and 4x; with all toggles off every golden is unchanged | `ideas-bevy.md` §3 |
| 5 | WP1.19 `wp/1.19-gpu-spans` | Named GPU time spans replace the fixed stamp slots; smoke, icons, UI and the overlay get their own span; a 120-frame store with average and p99; one F1 table of GPU spans and CPU laps; `PassTimes` stays as a view so the bench output does not change | 6 | Spans nest and close; a missing GPU feature shows "n/a"; bench output unchanged | `ideas-bevy.md` §4 |

Order and slots: 1 first (it makes tuning 2 fast). 3 touches no renderer
file and may run on the second laptop slot beside 1 or 2. 1, 2, 4 and 5 all
edit `crates/sf_render/src/renderer.rs` or `debug_ui.rs`, so run them one
after the other, never two at once. About 30 hours together.

Not quick wins, but decided by the research:
- **11.13d (amended):** stateless cross-fade that can be interrupted, a
  transition table with a "via" clip in `anim_look.ron`, dual-quaternion
  rows, upper-body mixes baked offline in 11.13e; no runtime mask. Clip
  marks as WP11.13h after 11.13f.
- **11.11j1 (amended):** reads the j0 mask; height blend also at borders
  between sim terrain types.
- **Later:** WP1.21 buffer viewer (haze mask, AO, bloom, shadow map,
  depth); WP1.22 split `renderer.rs` by feature (only when no other engine
  package runs; all GPU goldens must stay bit-identical); texture and model
  hot reload; WP11.11u `cull_px` and per-model `lod_px` (after a bench shows
  props matter).
- **Not taken:** Bevy's ECS, schedules, render world, render graph and
  async asset server; Fyrox's editor, scene graph, per-layer terrain passes,
  stateful animation machine and per-system particle sort. Reasons are in
  the two reports.

### Still open with the owner

Section 7, plus: whether the next batch uses a join branch again.

## 1. Goal

Make Staalfront look and play like a finished RTS in the style of Company
of Heroes with a Command & Conquer flavour, in its own Rust engine:

- vehicles, structures, infantry and props rebuilt after concept pictures;
- everything on the map destructible (trees, hedges, fences, walls,
  sandbags, houses, neutral structures; not rocks, cliffs, tank traps);
- engine upgrades (grade, light, shadows, decals, smoke, foliage, normal
  maps, SSAO, haze, bloom, dust);
- a new front-end menu and in-game HUD;
- game-rule fixes found on the way (economy, refusal feedback, cancel).

Nothing of this is in `main` yet. All of it collects in `join/look-v2`.
At the end: one final review on Opus high, then the join goes into `main`
as a merge commit.

## 2. Standing decisions

### Look
- Company of Heroes leads. Muted team colour. Light per mission. Prone is a
  real rule. Grain and vignette on. The Rust painter stays (no Blender
  pipeline). No aircraft in the game.
- Vehicle team share top-down 10–18 % at LOD0; panels at most 1.2 m.
- Structures: team share band (50,150) permille; factory barrel-vault
  roofs; barracks two plank huts; about 25 texels/m accepted; images 1024
  for footprints 2x2 and smaller, 2048 otherwise, with a VRAM budget.
- Ore crystals blue-grey. Buildings are hazed.
- Readability with all veils on: body dE 12 on the unit's island, 10.5 on
  the island's fade ring and far ground, no limit within 128 px of a glow.
- HUD: low three-block deck; 16:9 frame on ultrawide with a setting; muted
  health and selection colours with shape marks; display face Barlow
  Condensed (SIL OFL); UI sounds from `tools/sf_sound_gen`.
- Terrain tiles 512 px, 4 m repeat, crate `tools/sf_terrain_gen`.

### Game rules (18-12)
1. A structure under construction can be cancelled with a full refund.
2. A refused queue command gives the player a message.
3. Refinery storage goes from 2000 to 4000.
4. Defences switch off only below about 700 permille power.
5. Ore amount: no change until the economy probe exists.
6. B8 (language files) is struck until a translation is wanted.

### Process
- Model rule: every build and every fix round on Opus, effort medium
  (agent `bouwer-sonnet` or `bouwer-opus-low` with `model: opus`). Every
  plan, sweep, outcome check and fix plan on Fable, effort low (agent
  `onderzoeker` with `model: fable`). Final review Opus high.
- Cycle per package: build, Fable check with a fix plan, fix round by that
  plan, Fable re-sweep, merge into the join when the verdict and CI allow.
- At most 2 builders on the laptop (cargo slots a and b) plus 1 agent that
  does not load the laptop (read-only).
- Review as late as possible: stacked branches, nothing merged to `main`.
- Builders do not wait for CI. CI is read once, later, never polled.
- Build on without approval questions, look gates included.
- `target/` of a finished worktree may always be deleted.
- Concept pictures (Gemini) are allowed as reference, saved outside the
  repo only.

### Hard rules
- `CLAUDE.md`, `PLAN.md` §1 and §5, `docs/conventions.md`.
- `sf_sim` is deterministic: no floats, no HashMap iteration, no clock, no
  I/O.
- Clean-room (B5): no EA, OpenRA or Relic code, data or assets. Only
  `onderzoeker` and `reviewer` may check single facts against EA/OpenRA
  sources. Reference pictures are never committed.
- One work package per branch `wp/<number>-<name>`, always via PR. Merges
  only; no force-push, no rebase on shared branches.
- Never `cargo test --workspace` or a bare `cargo test` locally. Use:

  ```
  scripts/cargo-slot.sh <a|b> fmt -p <crates> -- --check
  scripts/cargo-slot.sh <a|b> clippy -j 2 -p <crates and reverse deps> --all-targets -- -D warnings
  python -I scripts/pick_tests.py --base <PR base> --run --slot <a|b>
  ```

  `SF_TEST_GPU=hardware` for local GPU runs; PR pictures and threshold
  measurements without it.
- `CLAUDE.md` and `.claude/agents/*` are not edited until the owner has
  read the proposed diff (see PR #271's body, WP0.107).
- Do not touch `wp/11.7f-1-rifleman-role` until 11.13a is in `main`.
- This project never runs on the home server.
- Talk to the owner in Dutch; the repo is in English.

## 3. State of `join/look-v2`

Head `7d97a1b2` (merge of PR #269, pushed 19-12 00:10). CI on that push
is green (read 01:20). The push before it, `370f1be6`, was green on Linux and
Windows.

In the join: the old engine, content and destruction lanes up to join
round j3; the test-speed packages; Meridian structures l0–l6; terrain
tiles and the tuft atlas (#268); the UI skin (#267); the HUD pictures
(#269).

Not in the join: the engine stack #253, #257, #259, #266, #272; #270;
#271; #273; #274.

## 4. Open PRs

CI as read once at 00:05 on 19-12. "9/9" means all nine checks green.

### Active

| PR | Branch | Base | Head | CI | Done | Remains | Plan or note |
|---|---|---|---|---|---|---|---|
| #253 | `wp/11.11k-haze` | join | `ff52755f` | 9/9 | Distance haze | Merge with its stack | `sweep-253-haze.md`, `fixplan-engine-stack.md` |
| #257 | `wp/11.11l-bloom` | #253 | `955ae818` | 9/9 | Bloom | Same | `sweep-257-bloom.md` |
| #259 | `wp/11.11k-2-haze-mask` | #257 | `da51a7be` | 9/9 | Haze mask, clear islands round units | Same | `sweep-259-haze-mask.md`, `haze-visible-design.md` |
| #266 | `wp/11.11p-dust-trails` | #259 | `5a878788` | 9/9 | Dust trails; fix steps 0–4 | Fable re-sweep, then merge the stack | `fixplan-engine-stack.md` |
| #272 | `wp/11.11t-engine-fixes` | #266 | `914dbdfd` | 9/9 | Fix steps 5–10: structures hazed, tiers test, decal zoom cut, road dust | Fable re-sweep. Two unsolved points, see §6 | `fixplan-engine-stack.md` |
| #269 | `wp/11.17h-hud-pictures` | join | `7726e8f2` | 9/9 | 47 build pictures, fix round, re-sweep says merge | **Merged into the join** at `7d97a1b2`; later-round items in the note | `fixplan-269-hud-pictures.md`, `resweep-269-fix1.md` |
| #273 | `wp/11.17g-ui-one-draw` | #269 | `8868fe1f` | all pending at 01:20 on the new head | Whole UI in one draw call (real game 5 to 1), atlas 1024 with the minimap in a slot, partial upload, tiling guard, pin `hud_draw_calls == 1`; local picker 5,296 passed, 0 failed | Builder finished at 01:17. Fable check next. Gaps: two minimap pictures 1 level off; an ore repaint uploads the whole slot. The builder force-pushed once (with lease) to add commit trailers, before the PR existed | `buildplan-11.17g-i.md` |
| #274 | `wp/0.14-playable-invariants` | join | `e18730ef` | 9/9 | Tests on shipped data: win, lose, every structure, every unit, both factions. Earn test ignored until storage is 4000 (all 11 seats fail at 2000) | Builder finished at 00:50 (local picker run: all passed, 160 targets). Fable check next. Gaps: no test checks that a vessel ends up on water; a shipyard whose exit is not on water is accepted (known, `docs/rules/buildings.md`) | `buildplan-rules-A-H.md` (package A) |
| #270 | `wp/0.105-state-tables` | join | `46ec6867` | 9/9 | State tables, playtest papers (docs) | Fable check or merge | `buildplan-rules-A-H.md` (F) |
| #271 | `wp/0.106-plan-paperwork` | join | `0f990aae` | 9/9 | `PLAN.md` and conventions brought to today's practice | Owner reads the seven `CLAUDE.md` proposals at the end of the body; merge | `buildplan-rules-A-H.md` (H) |

Both builders finished after midnight (00:50 and 01:17); the table shows
their final heads. Nothing is running.

### Older lanes (content is already in the join through join rounds)

These PRs stay open because review comes last. They are stacked; each
one's base is the PR before it.

| Lane | PRs, bottom to top | CI |
|---|---|---|
| Engine | #211, #215, #217, #219, #221, #224, #228, #238, #240, #243, #245 | all 9/9 |
| Content, vehicles | #213, #220, #223, #226, #230, #237, #239, #244; side: #241 | all 9/9 |
| Destruction | #218, #222, #225, #227, #231, #232, #233 | all 9/9 |
| Props v6 | #234, #242 | 2 red each on their own heads (known; fixed in the join) |
| Structures | #248, #250, #252, #255, #258, #260 | #248 2 red, #250, #252, #258 1 red each on their own heads (known; #260 at the top is 9/9) |
| Tools and CI | #216, #246, #254, #256 | green (#254 has 2 cancelled jobs) |

Notes: `look-v2-plan.md`, `engine-upgrades-plan.md`,
`rebuild-and-destruction-plan.md`, `structures-11.12l-plan.md`,
`structures-build-sheets.md`, the `sweep-*.md` files, `integration-check.md`,
`improvement-plan.md`.

## 5. Queue, in order

1. Read CI of #273 (the join and #274 are green).
2. Fable check of #273 and of #274 when their builders are done; fix
   rounds; merge.
3. 11.17i `wp/11.17i-hud-deck` (14 h), stacked on #273. Carry over from
   the #269 re-sweep: the loader box-filters on the CPU from the 240x176
   master and draws 1:1; the progress bar must not cover the role glyph;
   a 60 px deck tile has no room for the name (choose: no name plus
   tooltips, or the name elsewhere); extend the generator source pin when
   the filter moves to `sf_data::pictures`.
4. Rules packages from `buildplan-rules-A-H.md`: E 15.2b economy probe and
   G 0.15 guards (after A, #274); C 11.2e refusal feedback; B 6.12 cancel
   construction (alone, touches `sf_sim`; `Command::CancelStructure`,
   checksum tag 19, save tag 18); D 15.2a storage 4000 and defence cutoff
   700 (old saves and replays are then refused; accepted). D also turns on
   the ignored earn test of #274.
5. Engine stack: Fable re-sweep of #266 and #272, then merge #253, #257,
   #259, #266, #272 into the join.
6. `wp/0.13b-picker-lexer`; X1 `wp/11.11s-readability-sum`; X2 VRAM ledger
   (`improvement-plan.md`).
7. Then: 11.12s fx atlas (`content-11.12r-s-plan.md`); engine j1, j2 (tufts
   fade by distance), j3, q1, n2, r (`article-engine-check.md`); l7 (flag
   in full team colour); Veyran structures; neutral objects
   (`neutral-objects-plan.md`); infantry 11.13 (`infantry-11.13-plan.md`,
   includes the olive camo on `veyran_scout.glb`); HUD and menu packages
   b, c, j, d, k, e, 10.5b-1, f (`hud-plan.md`, `menu-plan.md`).
8. One picture of a Meridian base with everything together, once the
   stacks are in the join.
9. The final Opus-high review; the join into `main` as a merge commit.

## 6. Known open points

- Engine: a dark unhazed blot shows around a far unit. Ideas: shift the
  island up the screen by height/tan(pitch), or weaken haze near units.
- Engine: the dust trail is faint. The loader caps dust alpha at 0.6
  (`sf_data::effects`, `in_range("dust.effect alpha", .., 0.05, 0.6)`);
  about 0.85 is needed.
- No test checks the "within 128 px of a glow" readability tier.
- #269 later round: pin the runner call `set_sidebar_pictures`; centring
  measure above the glyph rows with the limit back at 1 px; harvester
  contrast up and the floor back at 3.00; heavy gun team picture; smaller
  or dimmer glyph disc.
- #267: steel does not read as steel yet; the disabled mark on small
  plates is a stub.
- Four `sf_game` tests fail only when two builders run at once
  (`runner::last_match_tests`, `quick_save_tests`, `replay_tests`,
  `save_tests::a_damaged_or_unknown_host_section_is_refused`); each passes
  alone. Cause not proven; likely shared temp folders. Belongs in 0.15.
- Worktree `agent-a554e3c29268ad4e1` (`wp/6.8b-structure-fire`) holds an
  unfinished merge with one conflict, uncommitted. It belongs to no
  running agent. Its commits are on origin. Left as found.

## 7. Questions for the owner (none blocks)

- Read the seven proposed `CLAUDE.md` and agent-file changes at the end of
  PR #271 (WP0.107 is built after that).
- Hotkey letters.
- 20 asset files without a licence line (motion-comic images, briefing
  voices): where they came from (for WP0.15).
- the antivirus exclusions; old CI caches.

## 8. Things outside the repo

- Concept pictures: on the owner's laptop, in the folder
  `staalfront-render\concept\` in his user folder (menu, vehicles,
  structures, infantry). Reference only; never commit.
- Barlow Condensed fonts (SemiBold, Bold, `OFL.txt`): same place, folder
  `staalfront-render\fonts\barlow\`. SemiBold is already in the repo under
  `assets/fonts/`.
- The owner's decisions are also kept in Claude Code's memory files for
  this project (model rule, agent cap, readability tiers, no CI wait,
  build on without asking). Section 2 repeats them.
- Worktrees: about 70 under `.claude/worktrees/` on the laptop. Every
  commit in them is on origin.

## 9. How to continue in a new chat

1. Read `CLAUDE.md`, `PLAN.md` §1 and §5, this file, then
   `notes/improvement-plan.md` and `notes/hud-plan.md`.
2. `git fetch origin`; `gh pr list --state open`; compare heads with §4.
3. Read CI once for the join and for #273 and #274.
4. Take the first item of §5. For a build: give the builder the plan file
   from `notes/`, an existing worktree or a new one from
   `origin/join/look-v2`, a cargo slot, and the builder commands of §2.
5. After each build: a Fable low check that returns its report as text
   (the `onderzoeker` agent does not write files); save the report next to
   the plans; fix round; re-sweep.
6. Before each merge into the join: `python -I scripts/pick_tests.py
   --check`, CI of the PR green, a merge commit, push, read the join's CI
   later.
7. Tell the owner in Dutch what changed, with pictures you looked at
   first.
