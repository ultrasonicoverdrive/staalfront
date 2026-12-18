# Proposal: five working-method ideas for Staalfront

Read-only, from `origin/join/look-v2` at `da9b4450`. Nothing was built or run. All numbers are either read from a file (source given) or computed by me from those; computed and assumed values are marked. Paths are relative to the repo root `C:\Users\Tijmen!\staalfront\.claude\worktrees\compassionate-lumiere-31daa0`.

---

## 1. State transition tables

### What exists

| Feature | Rules file | Has a table? | Verdict |
|---|---|---|---|
| Harvest cycle | `docs/rules/economy.md:214` ("The loop") | Yes: stage, what it does, leaves it when. Cases in prose at `:319`. | Best documented. Lacks a "player feedback" column and a row for a player order mid-cycle. |
| Unit orders | `docs/rules/orders.md:16` | Half: order, what the unit does, ends when. Refusals as a bullet list (`:32`). | Usable. No trigger column, no feedback column. |
| Repair and sell | `docs/rules/repair_sell.md:38` | Refusal table only. States in prose (`:52`, `:90`). | Medium. |
| Production queue | `docs/rules/production.md` | No. Prose under "Queues", "Pay, wait, speed", "Exit". | Worst. The states exist only as an enum in code. |
| Placement and construction | `docs/rules/buildings.md`, `construction.md`, `economy.md:677` | No. Spread over three files. | Worst. The lifecycle of one structure has no single place. |
| Abilities | none | n/a | No ability exists. `Command` has no deploy, capture or special action (`crates/sf_sim/src/command.rs:54-234`). Scatter is an order. |

### Gap

No table has a "feedback to the player" column. Two real gaps showed up while drafting (see the tables): refused queue commands are silent, and a structure under construction cannot be cancelled.

### Draft 1: production queue (one factory)

The hashed state is the item list, `done`, `repeat` and `rally` (`crates/sf_sim/src/production.rs:445-457`). `FactoryStatus` is derived each tick and not hashed (`production.rs:415-432`).

| State | Trigger | Result | Feedback to the player |
|---|---|---|---|
| any, factory stands | `QueueUnit` accepted (`production.rs:725-757`) | Item goes to the back. Nothing is paid yet. | `Training` announcement (`crates/sf_game/src/announce.rs:298-299`); sidebar tile. |
| any | `QueueUnit` refused: not standing, wrong factory, wrong faction, missing prerequisite, queue full at 5 (`production.rs:731-750`; `assets/config/production.ron:10`) | Nothing changes. Listed in `production_rejections` (`production.rs:626`). | **None found.** `sf_game` never reads `production_rejections`; only placement refusals are kept (`crates/sf_game/src/sim_thread.rs:1740`). No `QueueFull` handling in `crates/sf_game/src` (grep). |
| `Idle` | queue empty (`production.rs:911-913`) | Nothing. | Tile idle. |
| `Building` | each tick: prerequisite stands, speed above 0, tick charge paid (`production.rs:933-954`) | `done` rises by the speed permille; money leaves per tick. | Progress on the tile. |
| `Building` to `WaitingForMoney` | owner cannot pay the tick (`production.rs:945-947`) | Nothing paid, no progress. Tries again every tick. | Sidebar word "waiting credits" (`crates/sf_game/src/sidebar.rs:577,600`); `InsufficientFunds` at the start of the wait (`announce.rs:255-256,282-284`). |
| `Building` to `MissingPrerequisite(k)` | a required structure no longer stands (`production.rs:933-935`) | Holds. What was paid stays in the item. Goes on when it stands again. | Sidebar "needs X" (`sidebar.rs:580,603`); `OnHold` (`announce.rs:249-254`). |
| `Building` to `Stopped` | production speed 0 (`production.rs:937-940`) | Holds. Cannot happen with the shipped floor of 250 (`assets/config/power.ron:11`). | Sidebar "stopped" (`sidebar.rs:579`). |
| any to `NotStanding` | factory at zero hit points, or being sold (`production.rs:915-917`) | Queue kept, nothing advances. | No word: `sidebar.rs:581` maps it to nothing. |
| `Building` to `WaitingForExit` | `done` reaches the total (`production.rs:929-931,950-951`) | Pass 2 looks for a free spot. | none yet |
| `WaitingForExit` to `Building` or `Idle` | free spot within `exit_radius` 4 (`production.rs:967,1025-1039`; `production.ron:15`) | Unit spawned, item removed, `done` 0. With repeat on, a copy goes to the back (`:976-991`). Move order to the rally point (`:1007-1018`). | `UnitReady` (`announce.rs:298`). |
| `WaitingForExit` stays | no free spot, or entity limit (`production.rs:967-969`) | Queue holds. | Sidebar "exit blocked" (`sidebar.rs:578,601`); `OnHold`. |
| any | `CancelUnit` on place 0 (`production.rs:759-790`) | Item removed, all paid for it refunded, `done` 0. | `Cancelled` (`announce.rs:299`). Not heard when repeat refills the queue (`announce.rs:300`). |
| any | `CancelUnit` on a later place | Item removed. No refund, nothing was paid. | `Cancelled`. |
| any | `CancelUnit` on an empty place or the free harvester (`production.rs:774-777`) | Refused, `NothingToCancel`. | None. |
| any | `SetRepeat`, `SetRally` (`production.rs:792-825`) | Flag or cell set; rally off the map refused. | Loop button lit; rally marker. |
| any | factory destroyed or removed (`production.rs:904`) | Record dropped. Queue and paid progress lost, no refund (`production.rs:13-16`). | `StructureLost`. |
| free harvester | refinery completes (`production.rs:894-901`) | Enters the queue as a free item, goes straight to `WaitingForExit` (`:919-921`), takes no rally point (`:997`). | `UnitReady`. |

Interrupt: a power shortage lowers the speed permille for every state that advances (`production.rs:937,942`).

Not verified by a test I found: what happens to the paid part of the front item when the factory is sold. From `production.rs:904` and `repair.rs:17-19` it is lost.

### Draft 2: one structure, from ghost to gone

| State | Trigger | Result | Feedback to the player |
|---|---|---|---|
| build mode (UI only) | tile chosen (`crates/sf_game/src/build_mode.rs:135,146`) | Ghost under the cursor, verdict per cell from `preview_placement` (`crates/sf_sim/src/placement.rs:254`). | Ghost colours; exit marker. |
| build mode | right click or Esc (`build_mode.rs:157`) | Mode off, nothing sent. | Ghost gone. |
| build mode | left click (`build_mode.rs:199-204`) | `BuildStructure` sent. | see next rows |
| none to under construction | `BuildStructure` accepted (`placement.rs:456-481`) | Cells taken at once, `build_left` = build ticks, full hit points. Accepted with no credits at all (`docs/rules/economy.md:695-696`). | `Building` (`announce.rs:296`); scaffold and bar. |
| none | `BuildStructure` refused, 13 reasons (`placement.rs:45-72,482-493`) | Nothing placed. | `CannotDeploy` (`announce.rs:417-422`); words per reason (`crates/sf_game/src/placement_view.rs:224-243`). |
| under construction | tick, power allows, tick paid (`crates/sf_sim/src/construction.rs:137-150`) | `build_left` minus 1. | Bar rises. |
| under construction to stalled | owner cannot pay (`construction.rs:144-149`) | Waits, tries every tick. Lower slot is paid first (`economy.md:691-694`). | `InsufficientFunds`; sidebar waiting word (`sidebar.rs:552`). |
| under construction, slowed | power shortage (`construction.rs:137-142`) | Advances on a share of the ticks only. | `LowPower`. |
| under construction | player wants to cancel | **Not possible.** Repair and Sell are refused `UnderConstruction` (`crates/sf_sim/src/repair.rs:328-330`; `docs/rules/construction.md:149,154`). No refund path. | None. |
| under construction to gone | destroyed (`construction.md:76-81`) | Removed, no completion, no refund (`economy.md:697-699`). | `StructureLost`. |
| under construction to standing | `build_left` reaches 0 (`construction.rs:151-158`) | Counts for power, prerequisites, storage. A refinery gets its free harvester. | `StructureReady` (`announce.rs:296-297`); `NewOptions`. |
| standing to repairing | `Repair on`, hurt and not already repairing (`repair.rs:340-355`) | 1 hit point per tick, paid per tick (`assets/config/repair.ron:10,15`). | `Repairing`; repair sign. |
| repairing, waiting | owner cannot pay (`repair.rs:122-127`) | Flag stays, nothing gained. | Sign in warning colours (`crates/sf_game/src/repair_view.rs:91`). |
| repairing to standing | full hit points, `Repair off`, stops standing, or Sell (`repair.rs:10-11,356-360,368`) | Flag cleared. | Sign gone. |
| standing to selling | `Sell` (`repair.rs:365-373`) | Counts as gone at once: no power, no prerequisite, no storage. Selling the construction centre defeats the owner at once (`crates/sf_sim/tests/outcome.rs:641`). | `StructureSold`; sale bar. |
| selling | any Repair or Sell (`repair.rs:331-333`) | Refused `BeingSold`. **A sale cannot be cancelled.** | None; the UI filters the click. |
| selling to gone | 100 ticks pass (`repair.ron:18`) | Removed. Refund = price x 500 permille x hit points / maximum (`repair.rs:177-182`; `repair.ron:22`). | Credits rise. |
| selling to gone | destroyed first (`repair.rs:22`) | No refund. | `StructureLost`. |

### Proposal

Add one section "States" with such a table to `production.md` and one new file `docs/rules/structure_lifecycle.md` that links the three existing files. Then add a feedback column to the harvest and order tables, and a state table to `repair_sell.md`. Make it a line in the builder checklist: a WP that adds a command or a status enum adds its rows.

### Cost and recommendation

| Part | Hours |
|---|---|
| Paste and check the two drafts | 1 |
| Feedback column for harvest and orders, table for repair and sell | 3 |
| Fix the silent refusal (queue full, cancel refused) | 2 to 3, separate small WP |

**Recommendation: do now** for the two drafts (doc only). The rest **before the final review**.

---

## 2. Economy check

### The numbers

| Item | Value | Source | Kind |
|---|---|---|---|
| Tick | 1/20 s | `assets/config/harvest.ron:8-9` | read |
| Harvester load | 200 | `harvest.ron:12` | read |
| Mining | 4 per 8 ticks; full load 400 ticks (20 s) | `harvest.ron:15-16` | read |
| Unloading | 10 per 4 ticks; full load 80 ticks (4 s) | `harvest.ron:20-21` | read |
| Dock in and out plus unload | about 100 ticks | `harvest.ron:62` | read (file's own estimate) |
| Harvester speed | 1.2 cells/s, about 16.7 ticks a cell | `assets/config/unit_defs.ron:242` | read, computed |
| Credit per ore | 1 | `assets/config/money.ron:11` | read |
| Ore per cell | start 120, max 160 | `assets/config/ore.ron:14,16` | read |
| Regrowth | 1 per cell per 200 ticks = 0.3 per cell per minute | `ore.ron:19,23` | read, computed |
| Storage | refinery 2000, silo 1500 | `unit_defs.ron:98,224` | read |
| Starting credits | 4000 in every shipped match; 1000 in the sandbox | `assets/matches/m1.ron:32` and six other match files; `money.ron:14` | read |
| Build speed | 3/2 for everything | `assets/config/production.ron:23` | read |
| Repair | 1 hp per tick, full repair 25 % of price | `assets/config/repair.ron:10,15` | read |
| Sale | 5 s, 50 % back at full hit points | `repair.ron:18,22` | read |
| Shortage | speed = made x 1000 / used, floor 250; defences off in any shortage | `assets/config/power.ron:11,14` | read |
| Unfair AI | +25 % income | `assets/config/ai_bonus.ron:14` | read |
| Map m1 | 174 ore cells, six fields of 29; 3,480 per field | `docs/rules/ai.md:868` | measured by an earlier sweep |

Costs (credits, build seconds before the 3/2 speed, power), all `unit_defs.ron`: power plant 300, 15 s, +100 (`:85`). Refinery 1200, 40 s, -30, comes with a free harvester (`:99,101`). Barracks 400, 20 s, -20 (`:114`). Vehicle factory 1500, 50 s, -40, needs the refinery (`:127-128`). Radar 900, -50 (`:142`). Tower 500, -20 (`:157`). Advanced defences 900, -40 (`:171`). Shipyard 1000, -40 (`:185`). Silo 250, -10 (`:225`). Harvester 1100, 30 s (`:241`). Rifleman 100, 5 s (`:255`). Light tank 700, 20 s (`:343`). Heavy tank 1400, 40 s (`:357`).

### Sources

| Quantity | Value | Kind |
|---|---|---|
| Cycle of one harvester, ore D cells away | 400 + 100 + 33.3 x D ticks | computed |
| Income per harvester, D = 5 | 667 ticks, **360 per minute** | computed |
| Income per harvester, D = 10 | 833 ticks, **288 per minute** | computed; D is assumed |
| Income per harvester, D = 20 | 1167 ticks, 206 per minute | computed |
| Ceiling with no driving | 480 per minute | computed |
| Check against a measurement | two harvesters beside the refinery: about 600 per 1,000 ticks = 360 per minute each, later 400 per 1,000 ticks | measured, `docs/rules/ai.md:868-875` |
| One bay | 200 per about 100 ticks = about 2,400 per minute; serves about 8 harvesters | computed |
| First income after the start | plant 10 s, refinery 26.7 s, first trip about 45 s: about 80 s | computed; trip assumed |
| Regrowth of one field | 8.7 per minute (1.2 % of two harvesters' take) | computed; matches `ai.md:868` |
| Empty cell back to 120 | 20 minutes | `ore.ron:21` |
| All ore on m1 | 174 x 120 = **20,880**; half is 10,440 | computed from the measured cell count |
| One field with two harvesters | gone in about 5 minutes of mining; measured mined out at tick 9,000 to 10,000 | computed; measured `ai.md:873-875` |

Mining is 48 to 60 % of the cycle, so distance to the ore matters less than the mining rate.

### Sinks

| Quantity | Value | Kind |
|---|---|---|
| Opening: plant, refinery, barracks | 1,900 of 4,000 | `m1.ron:30-31` |
| Full power need of a full base | 250, so three plants (900) | computed |
| Spend rate of one vehicle factory on tanks | 700 per 13.3 s = **3,150 per minute** | computed |
| Spend rate of one barracks on riflemen | 100 per 3.3 s = **1,800 per minute** | computed |
| Harvesters needed to feed one vehicle factory | about 11 at 288 per minute | computed |
| Payback of a bought harvester | 1100 / 288 = 3.8 minutes, if ore lasts | computed |
| A harvester's price as a share of all ore on m1 | 5.3 % | computed |

### Caps

Storage caps what a harvester may unload, not what a player holds. A store above its capacity takes nothing until it is spent below (`money.ron:12-13`; `economy.md:565-572`). The queue is 5 per factory. There is no unit cap besides the entity limit.

### Snowballing and recovery

- Income does not compound much, because ore is finite and each extra harvester only empties the same field sooner.
- The army lead does compound. Measured in mirror games: army value after the first clash 80,000 against 14,400 between the two sites (`docs/rules/ai.md:1113`).
- Recovery after losing the only harvester: a harvester is a vehicle, so it needs the vehicle factory (1500, which needs the refinery). The cheaper way back is a second refinery for 1200. Below 1200 with nothing to sell there is no income ever. The AI has a rescue rule for exactly this (`tools/sf_headless/tests/ai_economy.rs:1443`, `a_money_deadlock_is_rescued_once_by_selling_what_covers_the_refinery`). The human gets no warning.

### The three biggest balance risks

1. **Spending outruns income by 6 to 11 times, and the ore is small and finite.** One factory can spend 1,800 to 3,150 a minute; one harvester brings about 290. So "waiting for credits" is the normal state and build times and the 3/2 speed hardly matter. Per player on m1 the lifetime budget is about 14,400 (4,000 plus half the ore). After a base of about 3,700 that is about 15 light tanks. Regrowth is about 26 a minute for three fields. (Computed; the cell count is measured.)
2. **Dead ends that cannot be undone.** A build is accepted with no money (`economy.md:695-696`), pays as it goes, cannot be cancelled or sold while it goes up (`construction.md:149,154`), and refunds nothing. A player who places a 1500 factory with 800 credits and no income has sunk 800 for good. Together with the harvester-loss case above, an early mistake can end the match economically without the game saying so.
3. **The refinery is priced against the harvester, and the start blocks the first unload.** 1200 buys a refinery with a 1100 harvester, a bay and 2000 storage; a harvester alone costs 1100 and needs a 1500 factory. Selling the refinery pays back 600, so a harvester can cost a net 600 (computed; I assume the free harvester stays after the sale, not verified). Also: 4000 starting credits against a 2000 store means the first harvester cannot unload until the player is below 2000. A player who builds only plant and refinery holds 2500 and sees a harvester stuck in the bay (computed from `m1.ron:32` and `unit_defs.ron:98`; not observed).

A fourth, smaller: any shortage switches every defence off (`power.ron:14`), and generation falls with hit points. The m1 tower goes dark when its plant is below 420 of 600 (`tools/sf_headless/tests/match_m1.rs:544`). Damaging one plant by 30 % disarms a base.

### Proposal

Write this as `docs/rules/economy_budget.md` with a "read / computed / assumed / measured" column. Add one ignored headless probe that prints, for m1 and m2 on shipped data: time of first income, income per minute per harvester count 1 to 4, time the near field is empty, total delivered at 10 and 20 minutes. Rerun it at each balance change. Decide the three risks before phase 15 tuning.

### Cost and recommendation

Doc: 2 hours. Probe: 4 to 6 hours. **Recommendation: doc now; probe before the final review** (before any balance round).

---

## 3. Playtest plan with the decision rule set beforehand

### What exists

The owner played M1 once and decisions followed (`PLAN.md:325-330`). Look gates are the owner judging pictures (`docs/progress.md:4701,4707`). There is a command recorder and replay (`crates/sf_game/src/record.rs`, `runner/replay.rs`, `tests/logic/record_replay.rs`). There is no written protocol, no rule fixed before a session, and no log of help given. No campaign mission is playable: every entry of `assets/campaigns/f1.ron` has `mission: None`. So "the first mission" today means the m1 skirmish.

### Gap

Verdicts are free text given after looking. Nothing separates "blocks the merge" from "taste". Nothing records whether the tester was helped.

### Proposal A: look gate

Fixed before the pictures are opened, stored with the WP:

| Watched | Result | Decision |
|---|---|---|
| At default zoom, per shot: can the faction be told in 2 seconds? | no on any shot | fix round, blocking |
| At default zoom: can the unit or structure type be told? | no on any shot | fix round, blocking |
| At far zoom: does it still read as the same thing? | no | fix round, blocking |
| Anything broken (holes, flicker, wrong team colour)? | yes | fix round, blocking |
| Closer to the concept than the last round? | no, twice in a row | stop the route, go to `onderzoeker` for a plan |
| Taste remarks | any | backlog, never blocking |

The shot list is fixed per gate: same three zooms, same light, same map spot, always from the real renderer. The owner answers yes or no per row first and writes remarks after.

### Proposal B: first match (m1), and later F1-M01

| Watched (from the recording where possible) | Result | Decision |
|---|---|---|
| Time to the first placed structure | over 2 minutes without help | add a start hint or pre-place the plant |
| Time to first income | over 4 minutes, or the harvester waits on a full store | lower starting credits or raise refinery storage |
| Times "insufficient funds" starts in the first 10 minutes | more than 6 | economy risk 1 is real: tune income before anything else |
| A structure stalled for more than 60 seconds | once or more | build cancel with refund |
| Tester finds repair, sell, rally unprompted | not found | UI hint; not blocking |
| Match length | under 8 or over 30 minutes | tune ore or opponent |
| Ore of the near field gone before the match is decided | yes | raise `start` or regrowth |
| Outcome | lost against the static opponent | blocking: the first match must be winnable by a new player |
| Tester says "what now?" | twice or more | objective line on screen |

Help log, one line per intervention: time, what the tester asked or did, what was said, level. Level H1 is "pointed at the screen", H2 is "explained a rule", H3 is "took the mouse". A step that needed H2 counts as failed for that row. Any H3 voids the session for timing rows. The file is `docs/playtests/<date>-<name>.md` with commit, build flags, tester, the table above filled in, the help log and the replay file name.

Optional tool: a headless reader that takes the recorded commands and prints the timing rows. 4 hours.

### Cost and recommendation

Protocol and template: 1.5 hours. One session: 1 hour of the owner. Tool: 4 hours, later. **Recommendation: do now** for the look-gate table (it costs nothing and the look WPs are running). The match protocol **before the final review**, with one tester who has not seen the game.

---

## 4. Plan-against-code drift audit

Sample of 36 rules. "Enforced" means a compiler rule, a CI step or a test fails when it is broken.

### Enforced and in the plan

| Rule | Enforcement |
|---|---|
| §5.1 no world mutation outside the tick | The world's only public `&mut self` methods are `step`, `schedule`, `schedule_sequenced` (`crates/sf_sim/src/world.rs:1680,1695,1718`). Other modules not checked exhaustively. |
| §5.2 no floats in `sf_sim` | `scripts/check-sim-determinism.sh` in CI (`.github/workflows/ci.yml:51-53`); clippy float lints (`crates/sf_sim/Cargo.toml:15-19`). |
| §5.3 no hash collections | Same script; `crates/sf_sim/clippy.toml`. |
| §1.1 `sf_sim` does not depend on `sf_render` | `sf_sim` depends on `sf_math` only (`crates/sf_sim/Cargo.toml:21-22`). |
| §6 checksums equal on Linux and Windows | `headless` and `headless-compare` jobs (`ci.yml:224-280`), 57 scenarios, equal to the 57 `.ron` files in `assets/scenarios/`. |
| Only `sf_thread_cpu` may use unsafe | Workspace `forbid` (`Cargo.toml`), `deny` in that crate (`crates/sf_thread_cpu/Cargo.toml:14`). Every crate manifest carries lints. |
| `sf_ai` acts by commands and sees only the fogged view | `crates/sf_ai/tests/fence.rs`; `ai_base.rs:250`. Test-enforced, not compile-enforced: `sf_ai` depends on `sf_sim`. |
| fmt and clippy with warnings denied | `ci.yml:46-50`. |

### Enforced, but not in PLAN.md

| Rule | Where it lives |
|---|---|
| Determinism lint also covers `sf_math` and `sf_ai`, plus clock, files and threads for `sf_ai` | script; conventions §5. PLAN §5.2 names `sf_sim` only. |
| Test tier table complete and correct | `pick_tests.py --check` (`ci.yml:68-72`); conventions §10. PLAN has no WP0.10 to WP0.13, only a note on WP0.9 (`PLAN.md:789`). |
| No test names a GPU backend itself | `sf_render/tests/test_gpu_options_guard.rs`; conventions §10 only. |
| Clippy in release mode on Linux | `ci.yml:48-50`; nowhere in the plan. |
| A match file needs a construction centre per player | `crates/sf_data/tests/match_files.rs:233`; rules file only. |
| The committed maps equal the generator's output | `match_m1.rs:310`, `map_m2.rs:39`. |

### Stale

| Text | Reality |
|---|---|
| `PLAN.md:8`, §12.1, §14.3, `CLAUDE.md`, conventions §3: builder models | Known. Also `CLAUDE.md` says both "`onderzoeker` (Opus, low)" and "`onderzoeker` on model fable"; the agent file says opus low. |
| PLAN §1.1 crate map and line 84 | Known. Missing: `tools/sf_look_preview`, `tools/sf_fx_gen` (root `Cargo.toml` members). |
| PLAN phase 11 | **No mention of any WP11.11 to 11.17**: zero matches for `11.1[1-9]` in `PLAN.md`. `docs/progress.md` names 28 distinct ones. Larger than the known 11.17 and 11.12r. |
| PLAN §12.2 step 2: "runs `cargo test`" | Builders run `pick_tests.py --run` (conventions §2). |
| PLAN §12.3: 3 to 4 agents, 5 at most | The owner's later limit of 2 laptop builders plus 1 read-only is not in the repo. |
| PLAN §13: "delivers a playable build per PR as an artifact" | CI uploads only the smoke screenshots and benchmark JSON (`ci.yml:192-198`). |
| PLAN §13: cloud agents build | Builds run on the laptop in slots (`scripts/cargo-slot.sh`, conventions §10). |
| PLAN §1.0 and conventions §10: `insta` for snapshots | No manifest lists `insta`. `proptest` is used in `sf_math` and `sf_cutscene` only. |

### Contradiction

| A | B |
|---|---|
| PLAN §13 and conventions `:258`: CI checks every PR on Linux and Windows | PLAN note `:196`, conventions `:229-230`, `ci.yml:30,87`: a PR runs lint and tests on Linux only. |
| §5.6: adding a unit means no Rust change | The builder checklist demands shipped numbers pinned by literals (conventions `:60`), e.g. `the_shipped_building_table_digest_is_pinned` (`crates/sf_bridge/tests/buildings.rs:296`). True for game code, false for tests. |
| conventions `:17`: branches are `wp/<number>-<name>` | Remote has `agents/*`, `assets/*`, `content/*`, `docs/*` branches. 274 remote branches in all. |
| conventions `:3-4`: PLAN and CLAUDE win | Both are the stale ones; the conventions page and the agent files are closer to practice. |

### Aspirational (stated, nothing enforces it)

| Rule | Finding |
|---|---|
| "No clock, no I/O" in `sf_sim` (`CLAUDE.md`) | The lint has those patterns for `sf_ai` only. `sf_sim/src` uses `std::time::Instant` in two test modules (`power/tests.rs:496`, `repair/tests.rs:990`). No non-test use found. |
| B8: all game text in language files, not in code | No language file exists under `assets/`. Words sit in look files and in code (`placement_view.rs:224-243`, `production_view.rs:221-225`). |
| §5.4 a scenario per gameplay WP | Reviewer only. I found no test that the scenario list in CI or `pinned.rs` is complete; today the counts match. |
| §5.5 a screenshot test per visual WP | Reviewer only. |
| §5.7 every rule in `docs/rules/` | Reviewer only. |
| §12.4 no asset without a licence line | No test compares `assets/LICENSES.md` with the asset tree. |
| §12.4 no dependency without motivation | No `deny.toml`; the conventions proposal was never adopted. |
| B11 no Red Alert files | `.gitignore:4-7` only; no CI check. |
| §2.4 60 fps with 1,000 units | Manual, on the laptop (`docs/bench/`). |
| Merge gate: a join merges only when green on both systems | Process. Branch protection not checked. |

### Not covered

PLAN §2 (camera), §9, §10, the per-WP acceptance criteria, conventions §12 (coordinates, model rules), the agent done-checklists item by item, `docs/architecture.md`, `content/CONVENTIONS.md`, GitHub branch protection.

### Proposal

1. One paperwork PR: rewrite PLAN §12 and §13 and the header line to today's practice, add phase 11 entries for 11.11 to 11.17 and phase 0 entries for 0.10 to 0.13, fix the crate map, resolve the two CI sentences. `CLAUDE.md` needs the owner's own approval.
2. Three small guards: clock and I/O patterns for `sf_sim` with test modules exempt; a test that every file in `assets/scenarios/*.ron` is in the CI list and in `pinned.rs`; a test that every asset file has a licence line.
3. Decide B8: either a language file WP, or strike the rule until translation is wanted.

### Cost and recommendation

Paperwork PR: 3 to 4 hours. Guards: 4 to 5 hours. Full audit of what I skipped: 6 to 8 hours. **Recommendation: paperwork now** (every agent reads PLAN first). **Guards and the full audit before the final review.**

---

## 5. Minimum playability invariants as headless tests

### What exists

| Invariant | Test today | Limit |
|---|---|---|
| Can be won | `the_human_wins_in_the_tick_the_opponents_construction_centre_falls` (`tools/sf_headless/tests/match_m1.rs:107`); `easy_wins_...`, `hard_wins_...` (`ai_levels.rs:118,136`); `the_game_wins_a_trigger_mission_by_its_clock_at_tick_600` (`crates/sf_game/tests/logic/trigger_match.rs:121`) | Pinned scenarios run on frozen copies of the definitions (`assets/scenarios/*_defs/`). A change to shipped data cannot fail them. |
| Can be lost | Unit level: `a_construction_centre_shot_down_defeats_its_owner_in_the_tick_it_died` (`crates/sf_sim/tests/outcome.rs:604`). Game level: `victory_and_defeat_are_announced_once...` (`crates/sf_game/tests/announcements.rs:409`). `the_seat_with_the_army_wins...` (`tournament_decided.rs:130`). | No test in which the human seat of a shipped match is beaten by the shipped AI. |
| Can earn | `the_harvest_pays_for_the_army` (`match_m1.rs:287`); `every_harvester_runs_whole_cycles` (`harvest.rs:110`); `four_harvesters_mine_and_bring_credits` (`ai_base.rs:235`) | Frozen data. Not from each shipped start state. |
| Can build every structure | `every_role_of_the_shipped_definitions_spawns` (`shipped_roles.rs:112`) places them. `every_rule_refuses_what_it_should...` (`placement.rs:59`) on the frozen WP6.1 tree. `every_unlocked_kind_has_its_prerequisites_in_the_same_roster` (`crates/sf_data/tests/campaign.rs:524`) at data level. | **Missing:** no test builds every shipped structure through the tech tree with money and waits for it to complete. |
| Can produce every unit | `the_vehicle_factory_has_a_queue_of_its_own_and_finishes_a_tank` (`production.rs:275`) and one infantry unit, frozen data | **Missing:** no test queues every shipped unit per faction and sees it leave the factory. Vessels and the shipyard are the likeliest to fail. |

### Proposal: one work package, "playable invariants"

One file `tools/sf_headless/tests/playable.rs` on the shipped definitions and shipped config, driven by the data so a new role is covered with no edit.

| Test | Asserts | Hours |
|---|---|---|
| Shared helper | world from shipped data, a flat test map with ore and water, tech-tree walk in dependency order | 3 |
| `a_shipped_match_can_be_won` | scripted player on m1 with shipped data reaches `Verdict::Won` for seat 0 | 1.5 |
| `a_shipped_match_can_be_lost` | idle human seat against the shipped AI on `m1_ai`: seat 0 is defeated before a tick bound | 1.5 |
| `every_seat_can_earn_from_its_start_state` | for each shipped match and seat: plant and refinery only, then ore delivered and credits above the post-build low; covers the store-above-capacity start | 1.5 |
| `every_buildable_structure_of_each_faction_goes_up` | each structure with a cost is accepted and completes, both factions | 1.5 |
| `every_producible_unit_of_each_faction_comes_out` | each unit with a cost appears in `produced()` within a bound; none left waiting for the exit | 1.5 |
| `the_opening_is_affordable_in_every_shipped_match` (in `sf_data`) | starting credits cover plant plus refinery | 0.5 |
| Tier rows, a short rules note, PR | | 1 |
| Review and one fix round | | 3 |
| **Total** | | **about 15** |

It touches no `sf_sim` source and moves no checksum, so it can run beside a look WP. Defects it finds are separate WPs.

**Recommendation: do now.** It is the only one of the five that guards the game against a data edit, and phase 15 is all data edits.

---

## Summary

| # | Idea | Exists | Gap | Cost (hours) | Recommendation |
|---|---|---|---|---|---|
| 1 | State tables | Harvest table; half tables for orders and repair | Production and structure lifecycle have none; no feedback column anywhere | 1 now, 3 later, 2 to 3 for the silent refusals | Two drafts now; rest before the final review |
| 2 | Economy check | Scattered measurements in `ai.md` and `economy.md` | No single budget; three risks undecided | 2 doc, 4 to 6 probe | Doc now; probe before the final review |
| 3 | Playtest plan | One played session; recorder and replay | No rule fixed beforehand; no help log | 1.5, plus 4 optional | Look-gate table now; match protocol before the final review |
| 4 | Drift audit | Lints and CI for determinism and tiers | PLAN lacks phase 11.11 to 11.17 and 0.10 to 0.13; four contradictions; ten rules unenforced | 3 to 4 paperwork, 4 to 5 guards, 6 to 8 full audit | Paperwork now; guards and full audit before the final review |
| 5 | Playability invariants | Win, lose and earn on frozen data | Nothing on shipped data; no build-all, no produce-all | about 15 | Do now |

## Open questions for the owner

| # | Question | Recommended answer |
|---|---|---|
| 1 | May a structure under construction be cancelled, with a refund of what was paid? | Yes, full refund. It removes the worst dead end (risk 2). |
| 2 | Should placement be refused when the player cannot pay the first tick, or stay accepted and wait? | Stay accepted, once cancel exists. |
| 3 | Is finite ore with near-zero regrowth intended? | Decide after the probe. My guess: raise `start` to about 300 a cell rather than regrowth, so fields last about 12 minutes. This moves pinned economy scenarios only where they read shipped data. |
| 4 | Keep the free harvester with the refinery at 1200 against 1100 for a harvester? | Keep it, but check the sell loop in the invariants WP and, if it holds, lower the refund of a refinery or raise its price. |
| 5 | 4000 starting credits against a 2000 store: change one? | Raise refinery storage to 4000. The player never sees a blocked first unload. |
| 6 | Should any shortage still switch every defence off? | Lower `defence_cutoff_permille` to about 700, so one scratched plant does not disarm a base. |
| 7 | Show a message when a queue command is refused (queue full)? | Yes, small WP; reuse the `CannotDeploy` path. |
| 8 | B8 language files: build or strike? | Strike until a translation is wanted; keep words in the look files, move the ones in code there. |
| 9 | May PLAN.md, conventions and `CLAUDE.md` be rewritten to today's practice in one paperwork PR? | Yes. `CLAUDE.md` only after you have read the diff yourself. |
| 10 | Who is the first outside tester, and is the m1 skirmish the test object until F1-M01 exists? | One person who has not seen the game; m1 against the easy AI. |
| 11 | Number and slot for the invariants WP? | Next free phase 0 number, built now beside the look work; it touches no `sf_sim` source. |

## What I could not verify

- Nothing was run. All timings are arithmetic on the data files, checked against the two measurements cited.
- Distance from refinery to ore on m1 and m2 (I assumed 5 to 20 cells).
- Whether the free harvester survives a sale of its refinery, and whether the paid part of a queue item is lost when the factory is sold.
- Whether the shipyard and vessels work end to end on shipped data.
- Whether every module of `sf_sim` keeps its mutators non-public; I checked `world.rs` only.
- Whether any test checks the CI scenario list for completeness; I found none in `pinned.rs`.
- GitHub branch protection and the content of the agent done-checklists.
- The owner's later agent decisions are not in the repo; I treated the repo text as stale on that basis only.

## Decisions (18-12-2026)

Tijmen answered "wat je het beste lijkt" to the six rule choices; the orchestrator adopts the recommendations:

1. A structure under construction can be cancelled with a full refund of what was paid. Placement stays accepted without money.
2. A refused queue command (queue full, nothing to cancel) gives the player a message.
3. Refinery storage goes from 2000 to 4000.
4. Defences switch off only below about 700 permille power, not in any shortage.
5. Ore amount: no change yet; build the economy probe first.
6. B8 (language files) is struck until a translation is wanted; words in code move to the look files.

Also adopted: the playable-invariants work package (about 15 h), the two state tables, the economy budget doc, the look-gate table, the three guards.

PLAN.md is brought up to date in its own paperwork PR. CLAUDE.md changes go in a separate PR that Tijmen reads himself before it merges.
