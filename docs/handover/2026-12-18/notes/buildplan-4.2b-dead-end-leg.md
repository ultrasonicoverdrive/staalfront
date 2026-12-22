# Build plan WP4.2b: a route search that never ends

Read-only work on `origin/main` and `origin/wp/5.7-force-fire-step-back`. Nothing was compiled or run; all costs and the map below are worked out by hand.

## 1. Diagnosis: right, with one extra condition

Loop, in `crates/sf_sim/src/path/job.rs` on `origin/main`:

- `next_leg` (884-903) returns a two-sector `Leg::Search` with `stop_in: Some(next)`.
- `refine` (1001-1006) truncates the cell path at the **first** cell in `next`; smoothing sets `route.frontier` to it and pops two portals.
- The following leg searches only `rect(next)`, or `next` plus the sector after it. From a pocket, `out.reached` is false (993-999) and, with no overlay, it returns `Progress::Replan`.
- `crates/sf_sim/src/path.rs` 848-858: `clear_plan`, `Wanted`, new ticket. The next tick starts a `Fresh` job from the same cell on the same graph, with the same result, for ever.

A pocket alone is not enough. If the abstract path itself goes through the pocket, the legs alternate correctly. The extra condition is that the pocket is a **shortcut the portal graph prices too high** (one portal in the middle of a run of up to 5), so the abstract path walks round inside the start sector while the two-sector search dips through the pocket. That explains the 1 in 6,000.

Smallest map I could build: 20 x 12, sectors A (x 0-15) and B (x 16-19). Rock at (14,4), (15,4), (16,9) and (17,0) to (17,9).

```
..................#.   y=0..3
..............##..#.   y=4
..................#.   y=5..8
................###.   y=9
....................   y=10..11
```

- Start (15,3), goal (18,10). Pocket = (16,0) to (16,8). Border runs y 0-3, 5-8, 10-11 give portals at y = 1, 6, 10.
- Cost to (15,10) in cell units: inside A 9.83; pocket by portals 13; true pocket walk 8.41.
- Abstract path is therefore [A(15,10), B(16,10)]. The union leg goes (15,3), (16,3), (16,4), (16,5), (15,6), ... and is cut at (16,3).
- The next leg from (16,3) to the goal inside B is impossible, so `Replan`. The direct line of sight is blocked by column 17.

## 2. Fix

Cut at the **last entry**: the cell after the last cell of the path that is not in `next`. That is about three lines at 1001-1006.

**Why it ends.** Invariant: the frontier can reach, inside its own sector, the next portal (or the goal).

- It holds at the start (start links), after single-sector legs and after steps (intra-sector edges).
- After a two-sector leg it now holds too, because the tail of the path from the cut to the target lies wholly in `next`.
- So no leg search fails without an overlay. Every leg pops at least one portal or reaches the goal; a job has at most `REFINE_LEGS` legs and each search at most 512 expansions.
- Budget: slices change only when a job finishes, not what it produces (`a_job_finishes_the_same_whatever_the_budget`). Routes keep at least half the tick budget.
- Overlays: unchanged. `ban_and_retry` grows `banned_len` up to `BAN_CAP`, otherwise `Failed`. Today's pocket case with an overlay ends as a false `Failed`; that disappears.
- Group fields: `stop_in` occurs only in `job.rs`, so fields are untouched. I did not read `field_build.rs` for a similar cut.

**Alternatives rejected.**

- **Wider leg after a failed leg:** the job does not know which neighbour it came from. It needs new job state or up to four searches, and the proof is harder.
- **Marking the pocket, or a connectivity check at the cut:** costs an extra resumable search, so new saved and hashed job state and different budget spending.
- **Whole leg to the target:** correct, but changes every border crossing.

## 3. Pins

The fix changes a route only when a two-sector leg enters the far sector more than once. Among those, the ones that work today will follow the cheapest union path instead of a walk inside `next`, so they can differ.

I estimate about 70% that no `.expected`, golden or checksum moves; this is not measured. A variant that touches strictly the failing case does not exist without new state or an extra search.

If a pin moves, re-pin it with the measured cause. The quality figure in `docs/rules/pathfinding.md` (1075 per thousand) may need re-measuring.

## 4. Determinism, save, checksum

No new field, no change to `write_hash` or the save format. The change is pure integer logic on `w.cells`.

## 5. Safety net

- **A tick counter on `Route`:** no. It is new hashed state and moves every checksum.
- **Stateless variant:** in the `Replan` arm, a `Fresh` job on its own epoch whose unit has not moved becomes `Stranded`; the existing stuck rule then gives the order up. It is about 10 lines, but after the fix no real map reaches it, so it cannot be pinned by a test.
- **Recommendation:** leave it out of this WP and note it as open in `docs/progress.md`. The sweep in section 6 guards the invariant.

## 6. Tests (`crates/sf_sim/src/path/tests.rs`, job level as in `a_job_finishes_the_same_whatever_the_budget`)

- `a_shortcut_through_a_dead_end_pocket_does_not_stall_the_route`: the map above; the job ends `Done`, the route is complete and its ring ends at the goal. Must be red before the fix.
- `a_leg_over_a_border_is_cut_at_its_last_entry`: same map; the first waypoint after the pocket is in A and no leg ends in a pocket cell.
- `the_dead_end_route_is_the_same_whatever_the_budget`: budgets `u32::MAX`, `MIN_NODE_BUDGET` and 61 give equal routes.
- `a_move_into_the_pocket_map_leaves_no_route_wanted`: through `Pathing`, `stats.waiting == 0` within 50 ticks.
- `no_job_asks_for_a_replan_on_random_border_maps`: xorshift with a fixed seed, about 40 maps of 36 x 20 with rock concentrated in columns 13-18, 25 routes each across the border; no `Progress::Replan`. It should stay under 1 s in debug; halve the map count if not. First count the failures before the fix and report the number; if it is 0, change the generator until it finds some.

Mutations:

- back to `position` (first entry) fails tests 1, 4 and 5;
- `truncate(at)` instead of `at + 1` fails test 2;
- cut at the target (whole leg) fails test 2.

## 7. Steps

| Step | Hours |
|---|---|
| Red tests 1 and 2 on the hand map; adjust cells if my hand costs are off | 1.0 |
| The fix plus the comment on `Leg::Search` (211-214) | 0.5 |
| Sweep test and the failure count before the fix | 1.0 |
| Mutations | 0.5 |
| Docs and PR | 0.5 |

Commands:

```
python -I scripts/cargo_slot.py a test -j 2 -p sf_sim --lib -- path::tests
python -I scripts/cargo_slot.py a clippy -j 2 -p sf_sim --all-targets -- -D warnings
python -I scripts/cargo_slot.py a fmt -p sf_sim -- --check
```

The `--lib -- path::tests` filter is my guess from the module layout.

Docs to change:

- `docs/rules/pathfinding.md` around lines 158-160 ("first one across the border" becomes last entry, with the reason);
- `docs/progress.md` (WP note; remove the "Open" line when 5.7 lands);
- the `PLAN.md` WP line.

Risks:

- pins move (section 3);
- the hand map does not trigger through a tie or a cost I got wrong; the sweep is the fallback reproducer;
- the 1-in-6,000 map may have a second cause, since the throwaway seed is not in the repo. `next_leg` returning `Err` also gives `Replan`.

Not verified:

- any behaviour at run time, including the exact step costs;
- whether `Refill` and `Continue` can break the invariant by another road;
- `field_build.rs`;
- that smoothing never moves the frontier off the cut cell (read only at `smooth`, about 1087).
