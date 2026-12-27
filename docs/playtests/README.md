# Playtests and look gates

How the owner judges pictures and play (WP0.105). The rule: **the questions and what each answer decides are written
down before the pictures are opened or the match is played.** The owner answers yes or no per row first and writes
remarks after. Taste never blocks a merge.

One file per session: `docs/playtests/<date>-<name>.md`, copied from [`TEMPLATE.md`](TEMPLATE.md).

## 1. Look gate

For a look WP. The table goes into the WP's PR (or its session file) before the pictures are made.

| # | Question (answer yes or no) | Answer that blocks | Decision |
|---|---|---|---|
| L1 | At the default zoom, per shot: can the faction be told within 2 seconds? | no on any shot | fix round, blocking |
| L2 | At the default zoom, per shot: can the unit or structure type be told? | no on any shot | fix round, blocking |
| L3 | At the far zoom: does it still read as the same thing? | no | fix round, blocking |
| L4 | Is anything broken (holes, flicker, wrong team colour)? | yes | fix round, blocking |
| L5 | Is it closer to the concept than the last round? | no, twice in a row | stop the route; `onderzoeker` writes a plan |
| L6 | Remarks of taste | any | backlog, never blocking |

### The fixed shot list

The same shots every round of a gate, so two rounds can be compared:

* **From the real game**, never a mock-up: `sf_game --match <match file> --focus <x,z> --shots <dir>
  --shots-zooms 0.12,0.30,0.60 --shots-tick <N>` (the flags are `crates/sf_game/src/args.rs`).
* **Three zooms**: close 0.12, default 0.30 (the camera's `start_zoom`, `assets/config/camera.ron`), far 0.60. The
  numbers are the ones earlier look rounds used (`docs/progress.md`, WP11.6p); a gate may name others, but keeps them
  for all its rounds.
* **The same light**: the same `--grade <preset>` (`assets/config/grade_look.ron`) in every round.
* **The same spot and tick**: the same match file, `--focus` and `--shots-tick` in every round.
* The command line goes into the session file, with the commit.

## 2. Match playtest

For a tester who has not seen the game. The object is the first campaign mission, F1-M01, started from **Campaign** in the
start menu, or the m1 skirmish against the easy computer opponent: `sf_game --match assets/matches/m1_ai.ron --ai easy`.
The same table serves both; F1-M02 is built too, the missions from F1-M03 on are not (`mission: None` in
`assets/campaigns/f1.ron`).

| # | Watched | Result that triggers | Decision |
|---|---|---|---|
| M1 | Time to the first placed structure | over 2 minutes without help | a start hint, or the plant placed at the start |
| M2 | Time to the first income | over 4 minutes, or a harvester waits in the bay on a full store | lower the starting credits or raise refinery storage |
| M3 | Times "not enough credits" starts in the first 10 minutes | more than 6 | economy risk: tune income before anything else |
| M4 | A structure stalled for more than 60 seconds | once or more | build cancel with refund (WP6.12) |
| M5 | The tester finds repair, sell and the rally point unasked | not found | a hint in the UI; not blocking |
| M6 | Match length | under 8 or over 30 minutes | tune the ore or the opponent |
| M7 | The ore near the base is gone before the match is decided | yes | raise the ore per cell or its regrowth |
| M8 | Outcome | lost | blocking: the first match must be winnable by a new player |
| M9 | The tester says "what now?" | twice or more | an objective line on screen |

Times are game time: ticks / 20 (20 ticks a second), read from the replay; during the session the watcher notes them
with a stopwatch. The match writes itself as `saves/last_match.sfsg` when it is decided (`docs/rules/save.md`, "WP13.2c");
`--record <file>` writes the commands as an `sf_headless` scenario (`docs/rules/hitch_log.md`). Both play back with
`--replay <file>` next to `--match` (`crates/sf_game/src/args.rs`); a save file names its own match and AI level, so give
the same match file. Copy the file away before the next match overwrites it.

## 3. Help log

One line per time the tester was helped: game time, what the tester asked or did, what was said, the level.

| Level | Means | Effect on the table |
|---|---|---|
| H1 | Pointed at the screen. | none |
| H2 | Explained a rule. | the row it helped with counts as failed |
| H3 | Took the mouse. | the session is void for every time row (M1, M2, M4, M6) |

## 4. Not done

* No tool reads the time rows from a replay yet; they are read by hand.
* No session has been run with this protocol yet.
