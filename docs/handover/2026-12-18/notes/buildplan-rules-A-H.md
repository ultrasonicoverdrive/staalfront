# Build plans A to H (Staalfront, base `origin/join/look-v2` at `da9b4450`)

Read-only. Nothing was built or run. Every "moves / does not move" statement below is from reading the code; the builder must confirm by measurement. Paths are relative to `C:\Users\Tijmen!\staalfront\.claude\worktrees\compassionate-lumiere-31daa0`.

## 0. Findings that shape the plans

| # | Finding | Source |
|---|---|---|
| 1 | All 57 scenarios run on frozen definitions or none, and carry their rule numbers inline (`power: Some((..., defence_cutoff_permille: 1000))`, storage, money). No `.expected` reads the shipped `power.ron` or the shipped storage. | `assets/scenarios/*.ron` (`unit_defs: Some("..._defs")` on 53; none on `command_mix`, `ore_256`, `terrain_256`, `wander_5000`); `tools/sf_headless/src/scenario.rs:180-226` |
| 2 | The defence cutoff is already a threshold, not a boolean. `defences_powered` is `speed >= defence_cutoff_permille`. Shipped value 1000 makes it "any shortage". Changing to 700 is a data edit only. | `crates/sf_sim/src/power.rs:161-165`; `assets/config/power.ron:14` |
| 3 | The power rules are hashed (section `I`) and are in the rules digest. So every world built from the shipped `power.ron` gets another checksum from tick 0. | `power.rs:97-99`; `crates/sf_sim/src/save/economy.rs:53-56` |
| 4 | What a structure has paid needs no stored state. A tick costs `C*(k+1)/T - C*k/T`, so paid so far is exactly `C*done/T` with `done = total - build_left`. Cancel needs no new column, no new checksum section, no save format change. | `crates/sf_sim/src/money.rs:11-14,56-63,200-212` |
| 5 | The AI sells only complete structures and never names one under construction. | `crates/sf_ai/src/economy.rs:404-415` (`!complete(o)` skipped) |
| 6 | The AI reads storage capacity in two rules: the savings cap (`cost.min(capacity * silo_percent / 100)`) and the silo rule (`stored*100 >= capacity*silo_percent`). Storage 4000 changes AI timing on shipped data. | `crates/sf_ai/src/base.rs:183-193`; `economy.rs:216-219` |
| 7 | Tick-exact AI numbers on shipped data are pinned in `crates/sf_game/tests/logic/ai_in_game.rs` (for example `the_opening_in_the_game_seat`, line 893). | that file, lines 710-735, 893-930 |
| 8 | A top-bar refusal line already exists: `self.refusal = Some((words, now))`, fed only by placement refusals. | `crates/sf_game/src/runner.rs:2123-2157`; `sim_thread.rs:1737-1743` |
| 9 | Announcements are voice lines from `sf_voice_gen` (Piper). A new spoken line is not possible under "sounds from `sf_sound_gen` only". | `tools/sf_voice_gen/src/lib.rs:433-443`; `crates/sf_audio/src/system.rs:1849` |
| 10 | Adding command or order tags did not bump the save format before (WP11.14k, "still format 8"). | `docs/rules/save.md:1993` |
| 11 | Licence lines measured with a simple matcher: 20 of 1,236 asset files have no line (9 `art/motion_comic/f1_m01/*`, 8 `audio/voice/briefing/*`, 3 `source/motion_comic/*`). 135 patterns in `LICENSES.md` match no file under `assets/` (most point at `../docs/...`). | my script on `assets/LICENSES.md` and `git ls-tree` |
| 12 | Clock and I/O in `sf_sim/src` today: only `power/tests.rs:496` and `repair/tests.rs:990,997,1017`. The word `Instant` alone cannot be a pattern: `ProjectileKind::Instant` and `TurnMode::Instant` are real variants. | grep on `crates/sf_sim/src` |
| 13 | With 4000 credits and a 2000 store the first unload is blocked until the player holds less than 2000. Plant, refinery and barracks cost 1900, which leaves 2100. | `assets/matches/m1.ron:32`; `unit_defs.ron:98`; `harvest.rs` `room()` |

## 1. Numbers and branches

| Pkg | WP | Branch | Base |
|---|---|---|---|
| A | 0.14 | `wp/0.14-playable-invariants` | `join/look-v2` |
| B | 6.12 | `wp/6.12-cancel-construction` | `join/look-v2`, after C is merged |
| C | 11.2e | `wp/11.2e-refusal-feedback` | `join/look-v2` |
| D | 15.2a | `wp/15.2a-storage-and-defence-cutoff` | `join/look-v2`, after A |
| E | 15.2b | `wp/15.2b-economy-probe` | `join/look-v2`, after A (shares its helper) |
| F | 0.105 | `wp/0.105-state-tables` | `join/look-v2` |
| G | 0.15 | `wp/0.15-guards` | `join/look-v2` |
| H | 0.106 | `wp/0.106-plan-paperwork` | `join/look-v2` |
| H2 | 0.107 | `wp/0.107-claude-md` | `join/look-v2` |

Used phase 0 numbers: 0.1 to 0.3, 0.9 to 0.13 (PLAN, `docs/progress.md`, remote branches) and 0.101 to 0.104 (doc packages). 0.4 to 0.8 were never used; I skip them to avoid confusion. Phase 6 is used to 6.11, 11.2 to 11.2d, 15 to 15.1b.

---

## A. WP0.14 Playable invariants (about 15 h)

Tests only. No `sf_sim` source. No checksum pinned.

| # | Step | Hours | Files | Pinned by |
|---|---|---|---|---|
| 1 | Shared helper: the game's world from shipped data through the public API (`GameSpec`, `render_recording`, `Scenario::build_world`, `sf_ai::match_ais`), as `save_game.rs:432-460` does. A reactive seat driver: "when X stands and credits allow, send Y". No fixed ticks. A tech-tree walk in dependency order from `UnitDefs`. | 3 | `tools/sf_headless/tests/common/shipped.rs` (new, no tests in it) | used by all below |
| 2 | `a_shipped_match_can_be_won`: driver on `m1`: plant, refinery, barracks, units on repeat, attack-move to the enemy construction centre; `Verdict::Won` for seat 0 before a bound. | 1.5 | `tools/sf_headless/tests/playable.rs` | itself |
| 3 | `a_shipped_match_can_be_lost`: idle seat 0 on `m1_ai` with the shipped normal AI; seat 0 defeated before the bound (today 13,177 in the game seat, `ai_in_game.rs:905`; use a bound of 20,000). | 1.5 | same | itself |
| 4 | `every_seat_can_earn_from_its_start_state`: every file in `assets/matches/` and each seat with credits: plant and refinery only, then ore delivered and credits above the post-build low within a bound. Fails today on finding 13. Mark it `#[ignore = "WP15.2a: refinery storage 4000"]`; D removes the ignore. | 1.5 | same | itself, after D |
| 5 | `every_buildable_structure_of_each_faction_goes_up`: every structure with a cost, both factions, flat test map with ore and water, completes. | 1.5 | same | itself |
| 6 | `every_producible_unit_of_each_faction_comes_out`: every unit with a cost appears in `produced()`; no factory left in `WaitingForExit`. Vessels need the shipyard on a shore. | 1.5 | same | itself |
| 7 | `the_opening_is_affordable_in_every_shipped_match`: starting credits cover plant plus refinery. | 0.5 | `crates/sf_data/tests/match_files.rs` | itself |
| 8 | Tier row (`long`, with a `why`: two full matches), a note in `docs/rules/match.md`, progress note, PR. | 1 | `scripts/test-tiers.tsv`, docs | `pick_tests.py --check` |
| 9 | Review and one fix round. | 3 | | |

Mutations to try (in a scratch copy of the assets, as `tournament_decided.rs:87` does): remove `requires` targets from one structure; set one unit's factory to a kind no faction builds; set m1 credits to 1000; delete the opponent's construction centre from `m1.ron`; block a factory exit.

Picker: `--also sf_headless/playable`. Delivers: the test list with run times, the list of defects found (each a new WP, not fixed here), no pictures.

Risks: run time in debug (two matches of 13,000 to 20,000 ticks; keep the target `long`). The seat driver must not copy the fixed-tick script of `assets/scenarios/match.ron`, or every balance edit breaks it. The shipyard may fail end to end; that is a finding, not a blocker.

---

## B. WP6.12 Cancel a structure under construction (about 16 h)

**Design: a new command `Command::CancelStructure { structure }`, not an extension of Sell.** Reasons: no existing scenario, save or recorded game holds the command, so no pin can move by construction; Sell keeps its meaning in old recordings; cancel does not depend on repair rules (Sell is ignored in a world without them, `repair.rs:377-380`). Cost: more touch points (below).

Rule: the sender must own it; it must be under construction (`build_left > 0`); refused otherwise with `NoSuchStructure`, `NotYours`, `NotUnderConstruction`. Accepted: the structure is removed with `World::despawn` in the same command (cells freed, no wreck, no death, no sale), then the owner gets `cost * (total - build_left) / total` back, into the store whatever its capacity, and off the `spent` statistic (the same refund as a cancelled unit, `production.rs:1103-1110`). Full refund whatever the hit points. Zero in a world without money. A structure that completed earlier in the same tick is refused (`construction.rs` order: construction advances before commands).

| # | Step | Hours | Files | Pinned by |
|---|---|---|---|---|
| 1 | Command, errors, `Cancellation { tick, id, kind, owner, refund }`, `World::cancellations()`, `World::cancel_rejections()` (two plain `Vec` fields on `World`, cleared with the other rejection lists at `world.rs:1723`, not hashed). Routing in `placement.rs:456-472` and the `=> false` list at `world.rs:2292-2298`. Move the refund helper to `money.rs` as `pub(crate)`; add `pub fn paid_so_far(cost, total, done)`. | 4 | `crates/sf_sim/src/{command,construction,money,placement,production,world,lib}.rs` | unit tests in `construction.rs`: refund equals the sum of `tick_cost` for every `done` in `0..=total` for several prices; cancel at tick 0 pays 0; stalled and power-slowed builds refund exactly what left the store; store above capacity keeps the refund; `spent` falls; cells free and buildable again in the same tick; refused cases listed; no `Completion`, no `Sale`, no death; a factory or refinery cancelled leaves no record and no free harvester |
| 2 | Pending-queue hash: tag 19 (tags in use run to 18, `checksum.rs:239-428`), fields index and generation. | 0.5 | `checksum.rs`, `checksum/tests.rs` | a test like `the_two_commands_have_their_own_numbers_in_the_pending_queue_hash` (`repair/tests.rs:838`) |
| 3 | Save: command tag 18, write and read arms. `FORMAT_VERSION` stays 8. Add the two lists as `_` in the `World` destructure (`save.rs:2098-2118`) and to the `economy_reports` flag (`save.rs:360-365`). | 1 | `save.rs`, `save/tests.rs` | `every_command()` (`save/tests.rs:83`), `command_tags_are_pinned` (`:444`) extended with 18; a round trip with a pending cancel |
| 4 | Headless: `Action::CancelStructure` (`scenario.rs:952,1893,2407`), `ExactCommand::CancelStructure` (`scenario/exact.rs:165,262,343`), `every_command` (`scenario/tests.rs:795`). | 1 | those files | `every_command_round_trips` (`scenario/tests.rs:902`) |
| 5 | New scenario `assets/scenarios/construction_cancel.ron` on the existing frozen `placement_defs` (do not edit it) with money inline: place, stall, cancel, re-place on the same cells, a refused cancel of a complete one and of an enemy's. `.expected`; the CI list (`ci.yml:248`); `ci_scenario_tests!` in `save_game.rs:176`; the list in `save_economy.rs:329`. | 2.5 | scenario, `.expected`, `ci.yml`, `tools/sf_headless/tests/construction_cancel.rs`, `save_game.rs`, `test-tiers.tsv` | the new `.expected`; story asserts (credits before and after, cell free); `<name>_through_save_files` |
| 6 | Compile fixes in exhaustive matches: `tools/sf_headless/tests/ai_army.rs:292`, `ai_base.rs:264`, `ai_economy.rs:296`, `ai_production.rs:1436`, `crates/sf_game/tests/logic/ai_in_game.rs:188`, `record_replay.rs:225,314`. Add one assert that no AI ever sends the command (next to `ai_production.rs:1465`). | 1 | those | compile, plus the assert |
| 7 | UI: in Sell mode a click on an own structure under construction is `Target::Cancel` and sends the command; the cursor is the sell cursor; Repair mode stays `Nothing`. Announcement `Cancelled` (existing sound) and a top-bar line with the credits returned, through the notice log C adds; words in the look file C adds. | 3 | `crates/sf_game/src/repair_mode.rs`, `repair_mode/tests.rs`, `sim_thread.rs`, `runner.rs`, `announce.rs` | `repair_mode/tests.rs` (target, cursor, click for each state); `tests/announcements.rs` (said once, only for the local player); a frame pair in `tests/gpu/repair_screenshot.rs` |
| 8 | Docs: `construction.md:149-154`, `economy.md:691-699`, the `money.rs` module text ("Nothing is refunded"), `repair_sell.md` (Sell is still refused `UnderConstruction`; the UI offers cancel), `save.md:129` plus a "WP6.12, still format 8" paragraph, `sidebar.md`, `cursor.md`, `announcements.md`, the lifecycle table of F. | 1 | docs | reviewer |
| 9 | Review and one fix round. | 2 | | |

**What moves and what does not (B).**

| Item | Moves? | Why |
|---|---|---|
| The 57 existing `.expected` | No | No scenario holds the command; no new hashed state; other commands keep their tags. |
| `crates/sf_sim/tests/golden.rs`, `bench_scene.rs` pins, AI digests (`ai_levels.rs:21-22`, `sf_ai/src/state.rs:844`) | No | Same reason; the AI never sends it. |
| Frozen `*_defs/` | No | Not touched. `placement_defs` is reused read-only. |
| Save format | No bump | Tag appended (precedent WP11.14k). A save with a pending cancel is not readable by an older build. Old saves load. |
| Pinned save file hash (`save_game.rs:333`, `ai_raid` at tick 970) and the v6 fixture | No | `ai_raid` holds no such command. |
| `a_structure_under_construction_or_being_sold_cannot_be_repaired_or_sold` (`repair/tests.rs:470`) | Stays as is | Sell and Repair are still refused. |
| `command_tags_are_pinned`, both `every_command` lists | Extended, not re-pinned | One new entry. |
| `repair_mode/tests.rs` (the case "under construction gives Nothing") | Changed for Sell mode | New rule. I did not read the test name. |
| AI rescue (`economy.rs:340-420`), power rule, defence logic | Unchanged | It reads `stalled` and sells complete structures only. |

Mutations: refund `done+1` or `done-1`; refund without removal; removal without refund; no owner check; accept a complete structure; clamp the refund at capacity; leave `spent` untouched; swap save tag 18 with Sell's 10; drop the hash arm.

Picker: `--also sf_headless/construction_cancel sf_headless/save_game sf_headless/pinned sf_sim/golden sf_game/repair_screenshot sf_game/ai_in_game sf_game/record_replay`. Delivers: the two repair-screenshot frames (scaffold under the sell cursor; empty site with credits back) from the real renderer, the measured statement that all 57 old pins held, the mutation table.

Risks: `sf_sim` WP, so it runs alone. `runner.rs` is also touched by PR #269. A cancel just before a structure dies returns all money; that is the adopted rule (open question 2).

---

## C. WP11.2e Feedback for refused queue commands (about 7 h)

No `sf_sim` change. No checksum moves. No save impact.

| # | Step | Hours | Files | Pinned by |
|---|---|---|---|---|
| 1 | Sim thread keeps the local-relevant sim notices the way it keeps placement refusals: after `step`, when `report.production_rejected > 0`, append `world.production_rejections()` to a capped shared log with a running total. `SimHandle::rejected_orders()`. | 1.5 | `crates/sf_game/src/sim_thread.rs` | `tests/sim_thread.rs`: a sixth `QueueUnit` shows up once with `QueueFull`; the cap holds |
| 2 | Runner reads it once per frame: for the local player only, sets the top-bar line (`self.refusal`) and raises the announcement with `raise_live`. `hud.rs` is not touched. | 1 | `runner.rs` | `tests/announcements.rs`: said once per refusal, never for another player, never in a replay |
| 3 | `Announcement::Refused`, event `announce.refused`. Words per reason from a new block `refusal_words` in `assets/config/production_look.ron` (`queue_full`, `nothing_to_cancel`, `needs`, `other`), read by `sf_data::production_look`. Not in `sidebar.ron`: PR #267 edits that file. | 1.5 | `announce.rs`, `announce/tests.rs`, `crates/sf_data/src/production_look.rs`, the RON | `the_19_events_are_pinned` becomes 20; `the_voice_channel_holds...` 25 to 26; `the_shipped_config_and_bank_know_every_event` 19 to 20; `the_shipped_look_is_pinned` (`production_look.rs:127`); a test that every `ProductionError` has words |
| 4 | Sound: one entry in `SOUNDS` (30 to 31): a short two-tone "refused" signal, `assets/audio/sfx/ui_refused.wav`, generated. Bank entry, `audio.ron` rule (priority 4, gap 2000 ms as a start), the default list in `sf_audio/src/config.rs:485`. No Red Alert mapping (B11 is optional; I checked no EA or OpenRA source). | 2 | `tools/sf_sound_gen/src/lib.rs`, `tests/generator.rs`, `assets/audio/bank.ron`, `assets/config/audio.ron`, `sf_audio`, `assets/LICENSES.md`, `docs/rules/audio.md`, `announcements.md` | the generator test (file equals generator output); the bank test above |
| 5 | Review and one fix round. | 1 | | |

Mutations: announce other players' refusals; announce every frame (no "seen" counter); drop the words for `NothingToCancel`; wrong event name.

Picker: `--also sf_game/announcements sf_game/sim_thread sf_sound_gen/generator sf_game/sidebar_screenshot`. Delivers: one in-game picture of the top bar with "queue full", the WAV, the listening note.

Risks: `runner.rs` overlaps PR #269. The tone shares the one voice channel; check it does not cut a unit voice (the announcer waits, `announce.rs:14-16`). `sf_sound_gen` says "fight sounds"; the doc line changes.

---

## D. WP15.2a Refinery storage 4000, defence cutoff 700 (about 7 h)

Two commits in one PR, each with its own measured re-pin list.

**Storage.** `assets/config/unit_defs.ron:98` `storage: 2000` to `4000`; comment at `:109` ("ten harvester loads" becomes twenty). The silo stays 1500.

**Cutoff.** `assets/config/power.ron:14` `1000` to `700`, with the comment. It is a threshold today (finding 2); nothing else is needed. With 700 the m1 opponent's tower goes dark when its plant is below 294 of 600 hit points instead of 420 (computed: used 70, dark when `100*hp/600*1000/70 < 700`).

| Item | Moves? | Why |
|---|---|---|
| All 57 `.expected` and every frozen `*_defs/` | No | Finding 1. `ai_base.ron:58` and the others write 1000 and their own storage. |
| `match_m1.rs:544-590` (tower dark below 420) | No | It runs the frozen `match` scenario. |
| `tools/sf_headless/tests/ai_rules.rs:155` (`<= 2000`), `ai_economy.rs:559` | No | Frozen `ai_base`; hand-made observation. |
| `crates/sf_sim/**` tests | No | Own rule literals. Only the comment `power.rs:26` quotes "shipped 1000"; reword it to name the file. |
| `crates/sf_data/tests/buildings.rs:551` and `:940-962` (the literal and the text needle `storage: 2000)`) | Yes | Shipped literal. |
| `crates/sf_bridge/tests/harvest.rs:169-170` `the_shipped_storage_reaches_the_world` | Yes | `[(Kind(2), 2000), (Kind(43), 1500)]`. |
| `crates/sf_data/src/power.rs:88` `the_shipped_numbers_are_pinned` | Yes | 1000. |
| `SHIPPED_BUILDINGS_DIGEST` (`sf_bridge/tests/buildings.rs:296`, `placement.rs:373`) | Expected no | `sf_sim/src/buildings.rs` has no storage field. Verify. |
| `crates/sf_game/tests/logic/ai_in_game.rs`: `the_opening_in_the_game_seat` (893), `the_goal_list_in_the_game_seat_with_the_floor_and_no_attack` (710, 12,097), `the_old_goal_list_still_completes_at_20_457` (732), `the_army_timing_in_the_game_seat` (533), `the_money_of_the_ai_in_the_game_seat_around_the_first_attack` (667), `the_ai_builds_its_base_in_the_game` (227) | Likely yes | Shipped data, tick-exact; finding 6 and the towers. |
| Headless tests on shipped assets: `tournament.rs`, `tournament_decided.rs`, `ai_duel.rs`, `ai_bonus.rs`, `ai_facing.rs`, `ai_army.rs`, `repair_rate.rs`, `units.rs` | Measure | They load `assets/config`. |
| `crates/sf_game/tests/gpu/defences_screenshot.rs:353` (`!defences_powered`) | Likely yes | Embedded shipped power rules; the scene may sit between 700 and 999. |
| Other `sf_game` gpu targets with a refinery or towers in view: `ai_screenshot`, `match_screenshot`, `harvest_screenshot`, `money_screenshot`, `sidebar_screenshot`, `power_screenshot`, `map_m2_screenshot` | Measure | The storage bar and the sim state at later ticks. The look and HUD work re-pins the same PNGs. |
| Save format | No | No migration. The rules digest of every shipped match changes, so saves, quick saves and last-match replays made before are refused as "rules or assets" (`save.md:1263`). Say so in the progress note. |
| AI code | No change | Its behaviour on shipped data changes through findings 3 and 6. The rescue rule does not read capacity. |

| # | Step | Hours | Pinned by |
|---|---|---|---|
| 1 | Storage edit; re-pin the two data literals; remove the ignore on A's `every_seat_can_earn_from_its_start_state`. | 1 | those tests; A's test turns green (the proof of the change) |
| 2 | Cutoff edit; re-pin `the_shipped_numbers_are_pinned`; add `the_shipped_cutoff_keeps_defences_at_700_and_drops_them_at_699` in `crates/sf_bridge/tests/power.rs` (totals 7 of 10 and 699 of 1000 through `speed_for` and a world). | 1 | the new test |
| 3 | Run the candidate list after each commit. For each failure: the old and new value and one measured cause sentence (revert the one RON line, old value returns). | 2.5 | the re-pinned literals |
| 4 | Docs: `power.md:83,107`, `defences.md:57-58` (say the scenario keeps 1000), `economy.md:536,584`, `buildings.md:327`, `ai.md:188` and a dated "measured before WP15.2a" mark on the tournament tables. | 1 | reviewer |
| 5 | Review and one fix round. | 1.5 | |

Mutations: edit a frozen `_defs` file by mistake (the pin must fail); cutoff 701 (the 700 test fails); storage 3999.

Picker: `--also sf_game/ai_in_game sf_game/defences_screenshot sf_game/ai_screenshot sf_game/match_screenshot sf_game/harvest_screenshot sf_game/money_screenshot sf_game/sidebar_screenshot sf_game/power_screenshot sf_headless/tournament sf_headless/tournament_decided sf_headless/playable sf_bridge/harvest sf_bridge/power sf_data/buildings`. Delivers: the re-pin table with causes; one match picture after a first unload at 4000 credits; changed goldens side by side if any.

Risks: golden PNG conflicts with the running look and HUD work; build D when those are merged. The AI gets slower or faster on shipped data; `a_shipped_match_can_be_lost` (A) is the guard.

---

## E. WP15.2b Economy probe and budget doc (about 8 h)

| # | Step | Hours | Files |
|---|---|---|---|
| 1 | `#[test] #[ignore]` `print_the_economy_of_m1_and_m2` on A's helper. For `m1` and `m2_ai` (seat 0, the opponent idle): plant and refinery by the driver, then N harvesters in all (1 to 4; the extra ones given by `SpawnUnit` at the refinery so their price does not blur income). Prints per map and N: tick of first delivery, delivered per minute over minutes 2 to 6, tick the near field is empty (ore cells within the harvester search radius of the refinery), delivered at 12,000 and 24,000 ticks. Fixed column format. | 4 | `tools/sf_headless/tests/economy_probe.rs`, `test-tiers.tsv` |
| 2 | A cheap non-ignored test of the measuring functions on a tiny hand-made field (so the probe cannot rot). | 1 | same |
| 3 | `docs/rules/economy_budget.md`: the proposal's tables with a kind column (read, computed, assumed, measured), the probe output with commit and date, the three risks, how to rerun. | 2 | docs |
| 4 | Review. | 1 | |

Run: `cargo test --release -p sf_headless --test economy_probe -- --ignored --nocapture` through `scripts/cargo-slot.sh`. Mutation: halve the harvester load in a scratch asset copy; the printed income must halve. Picker: `--also sf_headless/economy_probe`. Delivers: the printed table before D, and again after D in D's PR or a follow-up commit.

Risks: whether a spawned harvester starts mining by itself (the m1 opponent's does, `m1.ron` header; not verified for a `SpawnUnit` after tick 0). The public names for delivered ore and ore per cell were not checked.

---

## F. WP0.105 State tables and playtest papers (docs only, about 5 h)

| # | Step | Hours | Files |
|---|---|---|---|
| 1 | Section "States" in `docs/rules/production.md` from draft 1; check every file:line against the base. | 0.75 | that file |
| 2 | `docs/rules/structure_lifecycle.md` from draft 2, linking `buildings.md`, `construction.md`, `economy.md`, `repair_sell.md`; row in `docs/rules/README.md`. Leave the cancel row as "not possible (WP6.12 changes this)". | 0.75 | new file |
| 3 | Feedback column and a "player order mid-cycle" row in `economy.md:214`; trigger and feedback columns in `orders.md:16`. | 1.5 | those |
| 4 | State table in `repair_sell.md` (standing, repairing, waiting, selling, gone). | 1 | that file |
| 5 | `docs/playtests/README.md` (look-gate yes/no table, fixed shot list, help levels H1 to H3) and `docs/playtests/TEMPLATE.md` (match table, help log, commit, flags, replay file). Row in `docs/README.md`. | 1 | new files |

Pinned by: nothing; reviewer checks ten sampled rows against code. No build, no picker run beyond `pick_tests.py --check`. Proposal for the builder checklist line ("a WP that adds a command or status enum adds its rows") goes into H2, because it edits an agent file.

---

## G. WP0.15 Three guards (about 5 h)

| # | Step | Hours | Files | Pinned by |
|---|---|---|---|---|
| 1 | `sim_clock_io_patterns` in `scripts/check-sim-determinism.sh`: `\bstd::(fs|io|env|time|thread|process|net)\b`, `\bSystemTime\b`, `\bInstant::now\b`. Not bare `Instant` (finding 12). Exempt files named `tests.rs`, `*_tests.rs` and any path with `/tests/`. Inline `#[cfg(test)]` blocks are not exempt; none has a hit today. | 1.5 | the script, `scripts/tests/` | a script test with three fixture trees: a hit in `src/x.rs` fails, in `src/x/tests.rs` passes, `ProjectileKind::Instant` passes |
| 2 | `every_scenario_file_is_in_ci_and_pinned`: the set of `assets/scenarios/*.ron` equals the `for name in` list of `ci.yml:248` (parser exists, `save_game.rs:32-45`; move it to `tests/common`); each has a `.expected`; each `.expected` is named by an `include_str!` in some file under `tools/sf_headless/tests/`. Not `pinned.rs` alone: `props.rs`, `match_m1.rs`, `power.rs` and others pin their own. | 1.5 | `tools/sf_headless/tests/pinned.rs`, `common/mod.rs` | itself; 53 distinct `.expected` names are included today against 57 files, so expect up to four gaps to close or explain |
| 3 | `every_asset_file_has_a_licence_line`: every tracked file under `assets/` matches a backticked pattern in the first column of `assets/LICENSES.md` (exact path, `dir/*`, several per cell). Add the 20 missing lines (finding 11) with origin and licence from the WP notes that made them. Dead patterns are printed, not failed. | 1.5 | `crates/sf_data/tests/licences.rs` (new), `LICENSES.md`, `test-tiers.tsv` | itself |
| 4 | conventions §5 (move the "Proposal" lines on clock and I/O into the rule) and §8; review. | 0.5 | docs | |

Mutations: add `std::fs` to a scratch `sf_sim` file; drop one name from the CI list; add an unlisted file under `assets/`. Picker: `--also sf_headless/pinned sf_data/licences`. Risks: if the origin of a motion-comic or briefing-voice file is not written down anywhere, the builder stops and asks; it never guesses a licence. `assets/LICENSES.md` and `test-tiers.tsv` are appended by every running WP (merge conflicts, resolved by the orchestrator).

---

## H. WP0.106 PLAN.md to today's practice (about 4 h, docs only)

| Section | Replacement, in outline |
|---|---|
| Header line 8 | "Execution: see §12." No model names in the header. |
| §0 B8 | Struck through, with "struck 18-12-2026 (Tijmen): no language files until a translation is wanted; words live in the look files (`assets/config/*.ron`), not in code." Same edit in conventions §1. |
| §1.0 table, Tests row | `proptest` only; `insta` removed (no manifest lists it). Same in conventions §10. |
| §1.1 crate map | Add `tools/sf_look_preview`, `tools/sf_fx_gen`, `tools/sf_terrain_gen` (the last arrives with PR #268; add only what is on the base). Check against the root `Cargo.toml` members. |
| Phase 0 | Entries WP0.9 (dev opt-level), 0.10 (test tiers, picker, merge gate), 0.11 (build and CI speed, `SF_TEST_GPU`), 0.12 (shared test programs), 0.13 (join sync), 0.14 and 0.15 (planned), from `docs/progress.md:4479,4483,5022,5035,5051`. |
| Phase 0 note and §13, the two CI sentences | One sentence in both places: "A PR runs lint and the workspace tests on Linux; a push to a join or to main runs them on Linux and Windows; the headless scenarios and the checksum comparison run on both systems for every PR." Same in conventions `:258`. |
| §5 rule 2 and 3 | Name `sf_math` and `sf_ai` beside `sf_sim`; add "no clock, no I/O" as rule text with the script as enforcement (after G). |
| §5 rule 6 | Add: "tests pin shipped numbers with literals; that is not a game-code change." |
| Phase 6, 11, 15 | Add WP6.12, WP11.2e, WP15.2a, WP15.2b as planned entries. |
| Phase 11 | New entries: 11.11 look v2 engine (a-0 grade preview, a grade, b light, c sun shadows, d MSAA, e decals, f smoke, g foliage, h normal maps and painter, i SSAO, k haze, k-2 haze mask, l bloom, o part animation, p dust trails); 11.12 set v6 (a painter, b vehicles, f fx gen, g likeness harness, h vehicle kit, i arch kit, j and j2 tanks, k wheeled and vessels, l-0 to l-6 structures, o props, p body sizes, r terrain tiles); 11.14 props (a defs, b sim, c crushing, d save format 8, e in game, i drawn, j fx, k force fire); 11.16 test opt-level and 11.16b CI no-fail-fast; 11.17 HUD (a UI skin, h HUD pictures). One line each with date and state, taken from `docs/progress.md:4497-5068` and the PR titles. 11.13 and 11.15 have no branch or progress heading on the remote; the orchestrator supplies one line each. |
| §12.1 | Point at `.claude/agents/*.md` and conventions §3 as the single source for model and effort; keep the roles, drop the dated model history into one "history" line. |
| §12.2 step 2 | "runs `cargo fmt`, clippy, `python -I scripts/pick_tests.py --run` with `--also` for the WP's targets; never `cargo test --workspace`." Add the pre-review sweep by `onderzoeker`. |
| §12.3 | "At most two builders on the laptop and one agent that does not load it (read-only or cloud), decision Tijmen 17-12-2026." Keep the `sf_sim` one-at-a-time rule. Same in conventions `:38`. |
| §13 | Builds run on the laptop in slots (`scripts/cargo-slot.sh`); CI uploads smoke screenshots and benchmark JSON, no playable build per PR. |
| conventions `:17` | Branch rule: work packages use `wp/<number>-<name>`; other prefixes on the remote are historical. |

No test. Reviewer checks each replaced sentence against `ci.yml`, the root `Cargo.toml` and the agent files.

**H2. WP0.107 CLAUDE.md and agent files (separate PR, the owner reads the diff).**

1. First bullet: replace the three dated model rules with the rule in force (owner's decision of 18-12-2026: first build and fix round on Opus medium; Fable low checks and writes the fix plan). The owner confirms the wording.
2. One line for `onderzoeker`: today the file says both "(Opus, low)" and "on model fable"; `.claude/agents/onderzoeker.md` says opus low. Pick one.
3. Add: "At most two builders on the laptop plus one agent that does not load it."
4. Add: "Builders never run `cargo test --workspace`; they run `scripts/pick_tests.py --run`."
5. `sf_sim` line: add "enforced by `scripts/check-sim-determinism.sh`".
6. `.claude/agents/bouwer-sonnet.md` checklist: "a WP that adds a command or a status enum adds its rows to the state table in `docs/rules/`".
7. Agent descriptions: align model and effort with point 1.

---

## 2. Which packages touch what

| Pkg | `sf_sim` source | Overlap with running work | Loads the laptop |
|---|---|---|---|
| A | No | None in source. Shared: `test-tiers.tsv`, `progress.md`. | Yes |
| B | **Yes** | `runner.rs` (PR #269). No `hud.rs`, no `sf_ui`, no `sf_render`. | Yes |
| C | No | `runner.rs` (PR #269); `LICENSES.md`. Avoids `sidebar.ron` (PR #267). | Yes |
| D | Comment only (`power.rs:26`) | Golden PNGs of `sf_game` gpu tests, which the look and HUD work re-pins. | Yes |
| E | No | None. | Yes |
| F | No | `docs/rules/README.md` (PR #267 edits it). | No |
| G | No | `LICENSES.md`, `test-tiers.tsv`. | Yes, small |
| H, H2 | No | `docs/conventions.md`, `PLAN.md`. | No |

Only B changes `sf_sim` logic, so only B must run alone among sim work. D must not run beside B (both re-pin `ai_in_game.rs` territory and D edits one `sf_sim` comment). A, E, F, G, H can run beside the look and HUD work today. C and B wait for PR #269 or accept a small rebase in `runner.rs`.

## 3. Recommended order

1. Now, non-laptop slot: F, then H, then H2 (the owner reads H2).
2. Now, laptop slot beside the look work: A.
3. After A: E (first probe run, the "before" numbers) and G, one at a time in the same slot.
4. When PR #269 is merged: C.
5. After C: B, alone as the `sf_sim` package.
6. When the look and HUD goldens are quiet: D. It removes the ignore in A, then the probe of E is rerun and the budget doc gets the "after" column.
7. After D: decide ore amount (decision 5) from the two probe tables.

## 4. Open questions

| # | Question | Recommended answer |
|---|---|---|
| 1 | New command or Sell extended? | New command `CancelStructure`. No old pin or recording can change meaning. |
| 2 | Refund scaled by hit points? | No. Full refund of what was paid, as decided. Look again if a playtest shows cancel used to dodge losses. |
| 3 | Entry point for cancel? | Sell mode, click on the scaffold. No extra key now. |
| 4 | Sound for a refused queue command? | A generated two-tone signal, event `announce.refused`, no Red Alert mapping. A spoken line would need Piper. |
| 5 | Where do the refusal words live? | New block in `production_look.ron`. Moving the other words out of code (decision 6) is its own WP after the HUD work; it is not in A to H. |
| 6 | Exactly 700? | Yes. The m1 tower then holds until its plant is below 294 of 600. |
| 7 | Re-measure the tournament tables in `ai.md` after D? | Mark them dated in D; one release rerun after B and D. |
| 8 | Old saves and replays refused after D? | Accept. No migration for balance edits; note it in `progress.md`. |
| 9 | A's earn test ignored until D? | Yes, with the WP named in the ignore reason. |
| 10 | Licence guard: 135 patterns that match no file? | Print them, do not fail. A cleanup is a later doc package. |
| 11 | The 20 files without a licence line? | Add lines in G only where the origin is written down; otherwise ask the owner. |
| 12 | PLAN entries for 11.13 and 11.15? | The orchestrator gives one line each; nothing on the remote names them. |
| 13 | WP numbers above? | As in section 1; change freely before the branches exist. |

## 5. Not verified

- Nothing was compiled or run. Every "moves" entry marked "measure" or "likely" is a reading, not a result.
- That checksum tag 19 and save tag 18 are free (read from `checksum.rs:239-428` and `save.rs:869-887` only).
- Whether storage capacities are in the building digest; whether any `sf_game` golden PNG moves in D.
- The command list of `crates/sf_ai/tests/fence.rs`, and the test names in `repair_mode/tests.rs`.
- The exact `--also` spelling for modules of shared test programs (conventions say `crate/<file stem>` works).
- Whether a harvester spawned after tick 0 starts mining unasked; the public names for delivered ore and ore per cell.
- What `the_seat_with_the_army_wins...` and `tournament.rs` pin as literals.
- The 20 and 135 licence counts come from Python `fnmatch`, where `*` also crosses `/`; a stricter matcher gives at least 20.
- The origin of the motion-comic and briefing-voice files.
- No EA, OpenRA or Relic source was consulted.

## Decisions by the orchestrator (18-12-2026)

All thirteen open questions are settled as recommended. Order as in section 3.
