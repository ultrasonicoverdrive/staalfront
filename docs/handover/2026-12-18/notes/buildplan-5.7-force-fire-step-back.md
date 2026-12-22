# Build plan: force fire inside the minimum range steps back (WP5.7)

Read from `origin/main` only; nothing compiled or run. Unverified points are listed at the end.

## 0. Verdict

- **Simple.** One arm in `orders.rs`, one helper, two signatures that gain an `&Arsenal`. No new state, no save change, no hash change.
- **Not [xhigh].** About 3.5 hours for the builder, plus 1 hour if the arsenal threading fights the borrow checker.
- **WP number:** `WP5.7`, branch `wp/5.7-force-fire-step-back`. Phase 5 uses 5.1 to 5.6b; no `WP5.7` reference in `PLAN.md`, `docs` or `crates`, and no remote branch. `11.14l/m/n` are already used as names in the handover notes, so I avoided that series.

## 1. What happens today (checked in code)

| Case | Today | Where |
|---|---|---|
| Force fire (`AttackGround`, `AttackProp`) | Arrival is `first weapon range + edge`, so the unit counts as arrived. `can_fire_at` refuses every weapon whose minimum range covers the point. The unit stands for ever. | `crates/sf_sim/src/orders.rs` arm `Order::AttackGround(_) \| Order::AttackProp { .. }` (about line 765); `weapons.rs` `can_fire_at`, `in_reach` |
| Ordinary `Order::Attack` | Same shape, separate arm: walks to `reach_to(...)`, arrives, faces, never fires, keeps the order. `weapons.md` says "does not back away". | `orders.rs` `Order::Attack` arm; `docs/rules/weapons.md` section "Reach and minimum range" |
| Automatic target (`Pursue`) | Never picks a target inside the minimum range. A chaser whose target comes too close lets go (`too_close`) and returns to its order. | `targeting.rs` `check` (about line 676); `docs/rules/targeting.md` |

**Decision on scope:**
- **In scope: `AttackGround` and `AttackProp`.** They share one match arm and one `force_aim()`; splitting them would cost extra code and leave the same dead end for a prop. This goes one step past the owner's wording (which names `AttackGround`), so say it in the PR.
- **Out of scope: `Order::Attack` and automatic targets.** Separate arms, and a moving target raises oscillation questions. List it as an option in `props.md` "Gaps"; the new helper is reusable for it.

## 2. Shipped data

- **Weapons with a minimum range:** `howitzer` (range 10, min 3) and `battery_shell` (range 12, min 3) in `assets/config/weapon_defs.ron`. No others.
- **`siege_artillery`** (kind 21, tracked, speed 1, turret, one weapon `howitzer`): the only mobile unit affected.
- **`unmanned_artillery`** (kind 41, neutral structure, `battery_shell`): a structure takes no order at all (`props.md`), so nothing changes.
- **No shipped unit has several weapons with a minimum range.** The multi-weapon rule below is tested with fixtures only.
- **Immobile unit with an order** (`Motion::step` zero): no step back, it stands with the order as today. Not in shipped data.

## 3. The rule (builder implements exactly this)

In the `AttackGround | AttackProp` arm, before the existing `go_to(e, i, at, reach, ...)`:

**Trigger.** With `d2 = (at - pos).length_squared()` and `first` = the unit's first weapon, step back when all hold:
1. `first.min_range > 0` and `d2 < (first.min_range + edge).square()`. This is the exact complement of the minimum-range half of `weapons::in_reach`; use the same expression.
2. No weapon of the unit passes `in_reach(w, d2, edge, Fx::ZERO)`. A second weapon that can fire means no step back.
3. `m.step` is not zero.

Otherwise the arm runs unchanged.

**Destination.**
- `R = first.min_range + edge + margin`, with `margin = min(1/2 cell, (first.range - first.min_range) / 2)`. Name the constant `STEP_BACK_MARGIN`. For the howitzer `R` is 3.5 cells.
- Ray `v = pos - at`. If `v` is zero, use `Vec2::from_facing(e.facing[i], R)` (the unit drives straight ahead).
- Candidates in this fixed order: `at + v.with_length(R)`, then that vector rotated by facing steps `+32, -32, +64, -64, +96, -96` (`Vec2::rotate`).
- Take the first candidate that equals itself after `clamp(m.pos_min, m.pos_max)` and whose cell is passable for the unit's class (`ground.cost(class, cell).is_passable()`; a unit with no class counts as passable). This covers map edge, water, cliffs, structures and standing props.
- Call `go_to(e, i, candidate, ARRIVE_TOLERANCE, m, ground, path)` and ignore its result. No hull turn to the point this tick.

**Stopping.** Stateless: next tick the trigger is evaluated again. Once `d2 >= (min + edge)^2` the normal arm runs, counts as arrived and fires.

**No oscillation.** The normal arm never walks inward while the point is within range, and the trigger and the fire check use the same comparison. A unit pushed back inside simply steps out again.

**Giving up.**
- No candidate qualifies: the order ends at once. Call `finish(e, i, tick, bounds)`, then set `e.crowd[i].gave_up_at = Some(tick)`, the way the top of `run` does.
- Blocked by bodies: the existing WP4.7 `give_up` ends the order with the same record.
- What the player sees: the game's existing gave-up feedback (`World::gave_up_at` via `sim_snapshot.rs`), and the next queued order starts or the unit goes idle.
- Residual gap, to be written down: a candidate that is passable but cut off. The unit walks to the nearest reachable cell and, if still too close, stands with the order, as a `Move` to an unreachable point does today.

**Other units, groups, queue.**
- Force-fire orders form no formation and no flowfield group; `group_point` in `world.rs` covers only `Move` and `AttackMove`. Each of many units steps back along its own ray, so they fan out.
- Collisions and sidesteps are the normal `go_to` machinery.
- A queued force-fire order steps back when it becomes current. `AttackGround` still never ends by itself, so orders queued behind it wait as today.

**Wiring.** `orders::run` has no weapon table. Pass `&Arsenal` through `behavior::advance_all` into `orders::run` and use `Arsenal::weapons_of(def)`. Do **not** add a field to `UnitStats`: about forty fixtures build it by literal and it would move the rules digest.

## 4. Determinism, save, checksum, goldens

- **Determinism:** `Fx` only (`with_length`, `rotate`, `square`), fixed candidate order, slot-order weapon iteration. No floats, no map iteration.
- **Save and replay:** no new field, no save tag, no format version bump. A save taken mid-step-back resumes identically because the rule reads only position and order. An old replay with a force-fire order inside the minimum range diverges from the tick the unit starts to move; that is the intended rule change.
- **Checksum:** no new field. Order hash tags 9 and 10 are unchanged.
- **`.expected` files:** none should move. The only scenario with force-fire commands is `assets/scenarios/props_force_fire.ron`. Its siege gun at (62, 90) fires at a hedge at (70, 90) and at the ground at (66, 92), both beyond 3 cells, and the pinned falls prove it fires. If `props_force_fire.expected` moves, that is a bug in the trigger, not a re-pin.
- **Goldens:** `crates/sf_game/tests/gpu/force_fire_screenshot.rs` should not move; I did not check which unit it uses.

## 5. Tests (in `crates/sf_sim/src/weapons/tests.rs`, 32x32 maps, 200 ticks or fewer)

Replace `force_fire_inside_the_minimum_range_stands_and_never_fires_today` with:

1. `force_fire_inside_the_minimum_range_steps_back_and_fires`: shots above zero, final distance at least min, order still `AttackGround(point)`.
2. `the_step_back_goes_straight_away_from_the_point`: unit west of the point ends west of it, y unchanged within tolerance.
3. `after_the_step_back_the_unit_stands_still`: position identical over 100 further ticks, distance below `R + ARRIVE_TOLERANCE`.
4. `a_second_weapon_that_reaches_means_no_step_back`: weapon A min 2, weapon B min 0; position unchanged, shots above zero.
5. `a_second_weapon_out_of_range_still_steps_back`: weapon B range 1, point at 1.5.
6. `a_unit_on_the_point_steps_along_its_facing`.
7. `a_blocked_ray_takes_the_next_direction`: impassable cell on the ray; the unit ends outside min on the `+32` side.
8. `at_the_map_corner_the_step_back_stays_inside_the_map`.
9. `with_no_free_spot_the_order_ends_and_is_reported`: order `Idle`, `gave_up_at` set, and a queued `Move` starts.
10. `force_fire_on_a_prop_inside_the_minimum_range_steps_back`.
11. `an_attack_order_inside_the_minimum_range_still_stands`: pins the out-of-scope case.
12. `two_runs_of_the_step_back_have_the_same_checksum`: also save at mid-walk, restore, compare checksums at the end.

If a terrain fixture is awkward in `weapons/tests.rs`, tests 7 to 9 may go in `crates/sf_sim/tests/weapons.rs`.

**Mutations and the test that fails:**

| Mutation | Fails |
|---|---|
| Trigger `<` becomes `<=` | 3 |
| Drop the "no weapon reaches" condition | 4 |
| Check only the first weapon's reach instead of all | 5 |
| Ray sign flipped | 2 |
| Drop the zero-ray fallback | 6 |
| Drop the passability check | 7 |
| Drop the clamp check | 8 |
| Drop `finish` or `gave_up_at` | 9 |
| Restrict to `AttackGround` | 10 |
| Apply to `Order::Attack` | 11 |
| Margin zero | 3 or 1 (builder confirms which) |

## 6. Rules text

**`docs/rules/props.md`, table row `AttackGround`:** append "A point inside the minimum range: see 'Step back'."

**New bullet, replacing the first sentences of "Gaps":**

> **Step back (WP5.7, owner's decision 22-12-2026).** A unit with a force-fire order (ground or prop) whose point lies inside the minimum range of its first weapon, and that has no weapon that reaches the point from where it stands, moves away until the point is at the minimum range, then fires. It heads for a spot on the line from the point through the unit, at minimum range plus edge plus half a cell (or half the band between minimum range and range, if that is less). If that spot is off the map or on ground the unit cannot stand on, it tries the same distance turned 45, 90 and 135 degrees, clockwise first. With no spot the order ends as an order given up (the next queued order starts). A unit standing exactly on the point drives the way it faces. A unit that cannot move stands as before. The order, the save format and the checksum fields are unchanged.

**Gaps to keep or add:**
- A spot that is free but cut off leaves the unit standing at the nearest reachable cell.
- A weapon band narrower than a quarter cell is not handled.
- `Order::Attack` inside the minimum range still stands and does not fire (pinned by test 11); stepping back there is an open option.

**Also update:**
- `docs/rules/weapons.md`, the "does not back away" sentence: add the force-fire exception.
- `docs/rules/targeting.md`, the open item "Firing at the ground, and backing away": narrow it.
- The order table in the module doc of `orders.rs`.
- `docs/progress.md`.
- `PLAN.md`: add the WP5.7 line and remove B5 from the WP0.109 "Open" note.

## 7. Commands (slot a, targeted only; the wide run is CI's)

```
python -I scripts/cargo_slot.py a fmt --all -- --check
python -I scripts/cargo_slot.py a clippy -j 2 -p sf_sim --all-targets -- -D warnings
python -I scripts/cargo_slot.py a test -j 2 -p sf_sim --lib weapons::tests
python -I scripts/cargo_slot.py a test -j 2 -p sf_sim --lib orders
python -I scripts/cargo_slot.py a test -j 2 -p sf_sim --test weapons
python -I scripts/cargo_slot.py a test -j 2 -p sf_sim --test targeting
python -I scripts/cargo_slot.py a test -j 2 -p sf_headless --test props force_fire
python -I scripts/cargo_slot.py a test -j 2 -p sf_game --test logic force_fire
```

Also run the project's determinism script for `sf_sim` as the builder checklist prescribes.

## 8. Not verified

- **Borrowing:** whether `&self.arsenal` can be passed at the `advance_all` call site in `world.rs` without a conflict. I did not read that call.
- **API shapes:** the exact signatures of `Vec2::with_length` and `Vec2::rotate`, the conversion from `Vec2::cell()` to `Cell`, and which rotation sign is clockwise.
- **Stale route:** `go_to` keeps a route when it arrives with a wide `stop_at`. After the step back the route to the candidate may linger. Test 3 is there to catch any drift; if it fails, reset the route (`e.route.reset(i)`, `e.target[i] = None`) on the first tick the trigger is false while a route exists.
- **Tracked turn-around:** the siege gun must turn before driving away; the 200-tick budget is an estimate against the fixture's speed.
- **Give-up feedback:** I did not check what the game actually draws for `gave_up_at`.
- **Test targets:** the package name `sf_headless`, the `sf_game` test program name `logic`, and the name of the determinism script are inferred from paths and notes.
- **Game tests:** which units `crates/sf_game/tests/logic/force_fire.rs` and the GPU screenshot test use beyond a rifleman.
- **Branch number:** local-only branches in other worktrees could already use 5.7; I checked only the remote and the docs.
- **PLAN.md staleness:** it says PR #286 (WP0.109) is open, but the pinned test is already on `origin/main`.

No EA or OpenRA source was consulted.
