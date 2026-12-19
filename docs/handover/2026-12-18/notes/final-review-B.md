# Final review B (Opus high), join/look-v2 at 02b11019

CHANGES REQUESTED (scope B: sim, data, destruction, tests, CI)

I found no code blocker in my scope. The verdict is CHANGES REQUESTED for one reason only: CI has not finished on the reviewed tree. It becomes APPROVE when run 50456245789 passes all 15 jobs (finding 1). I posted no PR comment: the brief asked for text only and there is no single PR for this join.

What I checked (read-only: git show, git diff and grep, plus `gh run list` and `gh run view`; I ran no cargo and changed nothing):

- **Determinism in `sf_sim`:**
- No float, HashMap/HashSet, clock or I/O in the new code. `props.rs`, `terrain.rs`, `weapons.rs`, `orders.rs`, `units.rs`, `harvest.rs` and `world.rs` only use sorted Vecs.
- Every sort has a total key. `PropHurt` derives a full `Ord`. `crushed` is sorted as a whole tuple. `rank` sorts by `CreditKey`, which ends in the shooter id. `kinds` uses a stable sort and duplicates are refused.
- The kill-credit ranking for props comes from the set of hits, not from slot order.
- **Checksum coverage:**
- The new `World.props` is hashed in section `p`: the digest of rules and placements, plus every prop that took damage.
- `Arsenal.splashes`, `Props.hurt`, `Props.crushed` and `report` are scratch. They are cleared every tick before use (`update_all` always runs and clears `splashes`) and are named in the destructuring save code.
- The occupancy prop layer, `cell_prop`, `touched` and `Harvest.body_cells` are derived and rebuilt on restore (`mark_occupancy`, `rebuild_graphs`).
- Order tags 9 and 10 are in `write_hash`, `put_order` and `get_order`.
- The `body` table is in the rules digest (only when it differs from `size`). It is not in the per-tick hash; this is documented.
- **Save format 8:**
- The v7→v8 step appends an empty `p` and is checked strictly (section count, tags, trailing byte). v6 goes through both steps. Other versions are refused with their number.
- `Props::restore` refuses hit points above the kind, a bad direction, a fall at or after the save tick, a standing prop with a fall tick, and a different prop count.
- A save of a shipped match from before this branch now gets the `Rules` error, because the shipped `unit_defs` have bodies. That is a clean refusal.
- The frozen scenario defs have no bodies, so no existing `.expected` or golden value moved. I checked: the diff adds only the props scenario files.
- **Panics from commands:**
- `aim_of` checks the index against the length.
- `AttackProp` takes its aim from the world, not from the sender.
- `AttackGround` is clamped into the map.
- Crushers are only collected for units on the map.
- The splash clamp is safe because the map is at least 1x1.
- **CI and picker:**
- Every `assets/scenarios/*.expected` is in the headless loop of the CI file (diffed: no gaps).
- `--no-fail-fast` and `!cancelled()` are correct.
- The workflow uses `pull_request`, not `pull_request_target`, and no secrets.
- Picker: a model, RON or asset change selects the fast targets of every package that names `assets`. `pin` targets run on a `set_vN` change. Only `save_game`, `save_economy` and the gpu targets are left to CI, by design.
- **Merge:** `origin/main` has nothing that the join lacks, and `merge-tree` is clean.

| # | Sev | Status | Where | What is wrong | Failure scenario / what to do |
|---|---|---|---|---|---|
| 1 | blocker (process) | CONFIRMED | `.github/workflows/ci.yml:8-10` (`cancel-in-progress`); runs 50456052248, 50456245789 | The run on 02b11019 was cancelled by the push of 7c189f43, which only changes `HANDOVER.md`. Run 50456245789 on 7c189f43: lint (both OSes, with the determinism lint and `pick_tests.py --check`), headless on both OSes plus compare, and save-game (both) and save-economy (Linux) are green. Still running at my last read: workspace (both OSes), game (both OSes), headless-rest (both OSes, which holds `playable.rs`, `props.rs` and `save_props.rs`), and save-economy on Windows. The last fully green run is 7d97a1b2, before #270, #271, #273, #274, #275 and the engine stack joined. The `playable.rs` and `shipped.rs` of WP0.14 have never had a green join run. | Merge to main only after run 50456245789 is all green. Then run CI on the merge commit itself without pushing again in between, because the next push cancels the run. |
| 2 | should | CONFIRMED (code and doc); failure PLAUSIBLE | `crates/sf_sim/src/targeting.rs:524` (`farthest + widest`); `docs/rules/weapons.md:115-120` | The area a unit scans for its own targets does not include the contact distance of the new contact rule. The doc says this is "safe with the shipped data only, not by construction". No test pins that it stays safe. | Example: a later edit gives a short weapon or a much wider body. A demolition team then stands touching a harvester and never picks it on its own, with nothing failing. Add a test over all shipped kind pairs (scan radius ≥ contact), or add the widest body to `around`. |
| 3 | should | CONFIRMED | `tools/sf_headless/tests/ai_march.rs:226-236, 303-325` | Since the wide bodies, the AI staging rules of WP9.2a-2 make the exit spread worse: 1 to 9 cells with them, 0 to 2 without. The control test that showed the rules help was renamed and now only pins the numbers. This is in `docs/progress.md:4971, 4995`, but not in HANDOVER §6 or the queue. | The AI's waves leave in a straggle and no test will notice when it gets worse. Queue a tuning WP and list it in §6. |
| 4 | nit | CONFIRMED | `crates/sf_sim/src/save.rs` (`rebuild_occupancy`, the `AttackProp` check) | Restore accepts any `at`/`edge` on an `AttackProp` aimed at an indestructible prop. (The sweep already raised the fallen-prop case.) The live world can never make such an order. It is dropped before the walk stage of the next tick, but the restored checksum carries the false values. | Refuse a prop order at an indestructible prop. For a fallen prop, require the prop's own middle and edge, which can be worked out from where it was placed. |
| 5 | nit | PLAUSIBLE | `crates/sf_sim/src/orders.rs` (`AttackGround` arm, reach = range + edge) and `weapons.rs` `can_fire_at` (uses `min_range`) | A force-fire point inside the weapon's minimum range counts as arrived, but the weapon never fires. The unit stands for ever with the order. | Artillery force-fired at a spot next to itself does nothing and gives no message. Walk out to `min_range`, or refuse the order. |
| 6 | nit | CONFIRMED | `tools/sf_headless/tests/save_props.rs:64-70` | `every_props_scenario_restores_after_every_tick` is `#[ignore]` ("run in release") and no CI job runs ignored tests. | The claim "every tick of five scenarios restores to the pin" is checked by nothing automatic. Run it in the release step of the workspace group, or say in the doc comment that it is manual. |
| 7 | nit | CONFIRMED | `crates/sf_sim/src/props.rs:462, 612` | `def.push(at as u16)` and `self.def[i] + 1` overflow for a kind at position 65535, which needs 65,536 kinds. | Unreachable with real data. `u16::try_from` plus a cap on the number of kinds in `PropRules::new` would close it. |

Not raised again (known in HANDOVER §6 or the sweeps): the ignored earn test until storage is 4000; crushers not filtered by `restricts`; props not checked against terrain, ore or start objects; a 0 % weapon force-firing for ever; Ctrl shared with group-assign; the shipyard exit not checked against water.

Clean-room: I saw no EA, OpenRA or Relic text, tables or code in my scope. I checked no outside sources.

What I did not read:
- In full: `crates/sf_sim/src/props/tests.rs`, `crates/sf_data/tests/props.rs`, `tools/sf_headless/tests/props.rs` and `props_perf.rs` (read by test names and assert presence only), and `scripts/tests/test_pick_tests.py`.
- Row by row: `scripts/test-tiers.tsv`.
- The contents of the props scenario RON files and of the frozen `_defs` copies.
- `harvest/tests.rs`, `save/path_tests.rs`, `combat_tests.rs` and `save_fuzz.rs` beyond the diff headers.
- The sf_data look modules (`*_look.rs`, `pictures.rs`, `effects.rs`): presentation, scope A/C.
- The game-side force fire and `matchplay` beyond `with_props`.

Key files:
- <worktree>/crates\sf_sim\src\props.rs
- <worktree>/crates\sf_sim\src\props\save.rs
- <worktree>/crates\sf_sim\src\save.rs
- <worktree>/crates\sf_sim\src\save\migrate.rs
- <worktree>/crates\sf_sim\src\targeting.rs
- <worktree>/crates\sf_sim\src\weapons.rs
- <worktree>/tools\sf_headless\tests\ai_march.rs
- <worktree>/tools\sf_headless\tests\save_props.rs
- <worktree>/.github\workflows\ci.yml
