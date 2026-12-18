# Sweep #244 after round 4 (head 5fce215d, Fable low, 17-12-2026): READY FOR FINAL REVIEW, with a short list

Read-only: `git diff 7a10db73..5fce215d` (19 files, +388/-97), PR body, CI (9 jobs green on 5fce215d, incl. test game
15m37 and workspace 17m08). No cargo run here: every "mutation fails X" below is the builder's claim unless marked
"by reading".

## 1. Round-3 defects
- D1 harvest_screenshot red: FIXED. `harvest.rs:832-852` `queue_point`: row step = max(queue_step, body_cells), side gap
  = max(queue_gap, body_cells) unless 0. `body_cells` = widest harvester body, rounded up (harvest.rs:536-543).
  Pinned by `harvest/tests.rs` `queue_spots_are_spaced_by_the_harvester_body` (rules 2/2, body 11/5, expects 3/3 spots
  exactly; fails without the fix, by reading). Integers only; derived field left out of save, noted in save.rs.
- D2 26 binaries never ran: CI game job green now; PR body reports 51 binaries with --no-fail-fast. OK.
- D3 damage_screenshot: FIXED, see 4.
- D4 PR body: corrected (selection_screenshot "is not" back at main; D1 described).
- D5 stale docs: sandbox.rs:19 and crowd.rs:3 corrected.
- Weak pins: sandbox test now checks cell middles after the first tick; `start_harvest` lattice test added.
  Still open: see 5.

## 2. Contact rule `reach_to(range, edge, contact) = max(range + edge, contact)` (weapons.rs:1318)
Callers at 5fce215d (complete, grep over crates/):
- fire check: weapons.rs:1289 `can_fire` -> `in_reach` (1307).
- arrival: orders.rs:700 (`Order::Attack`), orders.rs:739 (`Order::Pursue` chase).
- target choice: targeting.rs:537 (`best_target` scan), :636/:642-644 (return fire, in reach and pursuit band),
  :676-692 (`check`: escaped, too_close, keep), :722 (`defence_check`), all through `Arsenal::best_against`
  (weapons.rs:837) or `reach_to` directly.
- Not converted, correctly: guard leash (orders.rs:680), projectile hit radius (projectiles.rs:285), vision
  (targeting.rs:342), min_range (weapons.rs:1309), splash.
They agree: every place that compared against `range + edge` now goes through `reach_to` with the same
`contact_of(e, i, j, units)`. Determinism: Fx only, no maps, no iteration order involved. `contact_of` counts half the
`body` for any Mobile kind (also one that flies and does not collide) and 0 for structures/objects.
"Only the satchel against the harvester changes": VERIFIED from data. weapon_defs.ron: every range except
satchel_charge (0.5) is >= 3; the largest contact is 1.1 + 1.1 = 2.2. Satchel shooter radius 0.25; only the harvester
has body/2 - size/2 = 0.35 > 0.25 (next: heavy tank and amphibious 0.25, equal, so no change).
Pins:
- `in_reach` / `reach_to`: weapons/tests.rs unit cases (both ends, min_range untouched). Good.
- End to end: `vehicle_body_sizes::a_satchel_charge_reaches_a_heavy_tank_and_a_harvester` (rest > 1.25, <= 1.35, hit).
GAPS (by reading):
- G1 arrival not pinned on its own. With `Order::Attack` the weapon stage fires on `can_fire` alone
  (weapons.rs:1097-1125), and a team still walking at the target faces it. Reverting orders.rs:700 to
  `range + radius` would very likely still give the hit; the team would just keep pressing on the harvester.
  orders.rs:739 (Pursue) has no test with a non-zero contact at all.
- G2 target choice not pinned: every `best_against` call in tests passes `Fx::ZERO` as contact. Passing ZERO at
  targeting.rs:537/636/676/722 would be caught by nothing. So an idle demolition team beside an enemy harvester
  (auto target -> Pursue -> fire) is untested.
- G3 `best_target` scan rectangle (targeting.rs:~523) is `farthest range + arsenal.widest()` where widest is the
  widest size radius (weapons.rs:773). The contact distance is not in it. Safe with shipped data (0.5 + 2.0 from the
  4x5 structure >= 1.35) but not by construction. Doc line or `max` with the contact bound.

## 3. Queue spots by body
Correct for mixed bodies: the widest harvester kind sets the spacing for all, which is >= the sum of any two radii.
Not pinned for two harvester kinds (a `max` -> `min`/first mutation is not caught); low value, one harvester kind
ships. Notes:
- N1 `body_at` is the `size` for a kind without a body, so the floor also applies in a world without bodies
  (step >= ceil(size)). The rules digest of such a world is unchanged, so a save/replay made with queue_step or a
  non-zero queue_gap below ceil(size) loads and then diverges. Shipped and frozen files (gap 3, step 2, size 1.5)
  are not affected; CI pins confirm. Doc line in economy.md is enough.
- N2 docs/rules/economy.md:882-883 still says "the next 3 cells out" (start 1 + step 2), directly above the new
  paragraph that says rows 1, 4, 7. assets/config/harvest.ron:72-80 comment says rows are queue_step apart and the
  value is 2, with no word on the floor of 3 (PLAN §5.6: the data file no longer says what the game does).
- N3 harvest_screenshot re-pins have stated, measured causes (old rule waits for 2; shipped pass asserts >= 2 after
  the settle). The control `without ... dy < 1.0` now has a thin margin (measured 0.8, was 0.3).

## 4. damage_screenshot assert
Back on, unconditional, both faction passes: damage_screenshot.rs:806-825 compares `FxPlayer::anchor_puffs_of(plant)`
before and after 40 ticks, plus a new `at_anchor > 0` so the check cannot pass on an empty count. Note: fx.rs:303
`anchor_puffs` is a production BTreeMap that exists "for the tests" and is never cleared (one entry per entity that
ever smoked at an anchor; negligible, but say so or prune on `clear_shown`). sf_game, not the sim: no determinism issue.

## 5. Known open items
- WP9.2a-2 exit spread worse (ai_march.rs:303-313: game 4 rules on 9 vs off 1; game 3 on 3 vs off 2/0): real
  regression in AI quality, unchanged since round 3, pinned exactly and stated. Fixing it is design work (staging
  spacing by body), not a fix round. ACCEPT for this PR, but it needs (a) an owner decision line like the m1_ai one
  and (b) a line in docs/rules/ai.md (grep finds no "exit spread" there) plus a follow-up WP entry.
- Mixed-kind groups unpinned (path/body_tests.rs uses one kind): ACCEPT; cheap test: one wide + three narrow with a
  narrow member first, assert the least pairwise slot distance >= the wide body (catches "widest" -> "first").
- Parking spots 1 cell apart (harvest.rs:859-871, park_spread 5): already overlapping on main (size 1.5 on 1 cell);
  `park_near_tenths` 20 absorbs the push. With 2.2 the outer of five in a row could sit beyond 2 cells and keep
  re-walking every retry_period. Not measured by anyone. ACCEPT with a doc line; smallest test: five idle harvesters
  with no ore, assert all positions unchanged over the last 200 ticks. Smallest fix if it fails: multiply `lateral`
  by `body_cells`.
- No pin that the bridge digest holds bodies: ACCEPT; 3-line test in sf_bridge: `unit_table(&shipped)` has
  `body_digest() != 0` and `body_of(harvester) == Fx::from_ratio(11, 5)`.
- Sandbox lattice-2 mutation in `schedule` not caught: not a defect (step 3 is margin; honest in the PR body). The
  test doc at sandbox.rs:544 still reads as if it pins it. Smallest pin: in the same test assert every pair of units
  of one side is >= `unit_lattice(&defs)` cells apart (Chebyshev) after the first tick.
- Force fire on a prop ignores body contact: NOT part of #244 (no AttackGround/AttackProp on this branch; it is on
  join/look-v2, WP11.14k). A prop is an Object: contact counts 0 for it and props are not crowd bodies, so the wide
  body of a target does not arise. Belongs to the join; a line in props.md there. Not checked further.

## 6. Re-pins and claims
- Re-pins in round 4, all with a stated cause: harvest_screenshot (2), save_sim_thread (tank start searched over
  ticks 2..9 because the death tick moved 1121 -> 1122 onto a `Repairing` tick; the checks are unchanged, the search
  is a fit to chance but honest and printed), vehicle_body_sizes satchel test flipped (decision).
- "No checksum pin moved": consistent with the diff (no `.expected`, no pin constants touched) and green CI.
- Unproven here (need cargo): every mutation claim; "queue reaches three at tick 1350"; "270 ticks"; rest 1.32.
- docs/progress.md:4595 status line still says "fix round 2".
- PR body "used by ... the chase checks in targeting::check / return_fire": true by reading.

## Defect list for the builder (all small; none blocks the rule itself)
1. G2: add a pin for target choice with contact (sf_sim tests/targeting.rs or vehicle_body_sizes): idle demolition
   team 1.30 cells from an enemy harvester, combat on, no order -> the harvester is hit. Plus one
   `best_against(.., contact, true)` case in weapons/tests.rs (Some with contact, None with ZERO).
2. G1: pin arrival: after `Order::Attack` in a world without combat the team stops and the harvester is not shoved
   (victim position unchanged over 100 ticks), or state in the PR that arrival is unpinned.
3. N2: economy.md:882-883 and harvest.ron:72-80 comment.
4. progress.md:4595 status line; ai.md line + owner decision for the exit spread.
5. Optional pins: sandbox same-side spacing, bridge body digest, mixed-kind slots, parking measurement, G3 doc line,
   N1 doc line.
