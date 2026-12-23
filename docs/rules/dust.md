# Dust behind moving vehicles (WP11.11p, presentation only)

Two sources of dust behind every moving tracked, wheeled or hover vehicle the local player sees. Nothing here reads or writes
`sf_sim`; no checksum depends on it (`the_checksum_of_a_world_is_the_same_with_dust_on_and_off`). `--dust on|off` (default on) and
`dust.enabled` in `assets/config/effects.ron`. All numbers are in the `dust` block and the `dust_trail` effect of `effects.ron`,
range-checked on load (`sf_data::effects`).

## Where the plan and the code differ (the code wins)

* **Drawn on the ground before the models, not as soft puffs after them.** The plan has "smoke class (lit, soft), today's puffs". Built
  that way first, the dust had to stay nearly invisible: the readability limits leave almost no room for a veil over a unit (the day
  light on grass bore a veil of 0.022 over body and ground before the body limit of dE 12 was missed; measured with the soft puffs), and a
  vehicle in a column drives through its leader's dust. So the dust is drawn as flat discs in a draw of its own, after the terrain, the
  decals and the contact shadows and **before every model** (`Renderer::set_ground_effects`): a unit or a structure covers the dust where
  it stands and is never under it, however thick the dust is. It reads as dust lying low on the ground. Since the fix round of 18-12-2026
  a disc really lies on the ground: the effects shader's `vs_ground` lays the quad in the world's x/z plane, `lift_m` above the ground,
  each corner projected, its size in metres; before, it was the effects' screen-facing quad with the depth of its middle, and the half
  over nearer ground was hidden by that ground (see "How it is drawn").
* **Ground types.** The plan names dry earth, sand, grass, road, mud and water. The shipped types are `grass`, `road`, `water`, `rock`,
  `ore`, `bridge`. The `road` is drawn as packed dry earth; the bare ground of the ore field is the only loose earth. So: ore field the
  most (amount 1), **road less (0.7)**, grass little (0.35), water, bare rock and a bridge deck none (any dust on the deck, even at opacity 0.1,
  took a unit on it under the body limit: overcast, photo deck, dE 11.66; without dust it holds). The plan's "road:
  a thin haze, less than grass" assumed a paved road; with the road drawn as earth it is above grass here. One number each in RON.
* **No model anchors.** No shipped model has `fx_dust_l` / `fx_dust_r`, so the sources come from the role's size (`rear_share`,
  `gauge_share` of its length) and its facing.

## What it does

Each frame the runner calls `FxPlayer::dust_of_frame` (before `frame_with`) with the two switches, the map's terrain layer and the light
a level ground gets. With `--dust off` it does nothing. Otherwise, for every view of the snapshot:

1. a role with a movement class in `dust.classes` (tracked 1, wheeled 0.9, hover 0.4; foot and water are not listed; structures never move);
2. it covered at least `min_speed_mps` (0.8 m/s) in the last tick, or turned at least `turn_burst.min_steps_per_tick` (3 of 256) facing
   steps (a pivot, which has no speed);
3. `snapshot.view_shown`: a unit in the fog or the shroud makes none (the same gate as the exhaust);
4. on the screen (`cull_margin`), and ground with dust (amount above 0) under at least one of its two sources: a vehicle on a bridge
   deck, on rock or on water takes no place under the cap. Of these, at most `max_sources` (96) make dust: when there are more, the ones
   nearest the middle of the screen (squared pixel distance, ties by entity order, so the same ones every frame while nothing moves);
   the rest are counted in `dust_sources_capped`. The kept ones make their dust in entity order;
5. two sources, `rear_share` (0.45) of the model's length behind the middle and `gauge_share` (0.2) of it to each side; the terrain type
   of the 4 m gameplay cell under *each source* (`fx::terrain_under`, the map's layer; outside the map none) picks the amount and the puff;
6. puffs per second and source = `per_second_at_full` (14) x `min(speed / full_speed_mps, 1)` (full at 8 m/s) x the ground's `amount` x
   the class factor; a pivot uses `turn_burst.per_second` (14) instead of the speed term. None at strategic zoom, `limits.middle_factor`
   (half) at middle zoom, none while the paused snapshot has stood on one tick longer than `still_after_s`;
7. each puff is kicked `kick_mps` (0.7) against the motion (out from the middle for a pivot) and drifts with `wind_mps`.

The colour of a puff is the ground's colour in `terrain_look.ron` taken `lighten` of the way to `pale` (`Dust::puff_colour`, one function,
read by the game's tables and by the readability test), times the light a level ground gets in the light in force (`Lighting::lit` of
straight up; the effects pipeline does not light), so dust is the same earth, paler, by day and at dusk. Table (`by_terrain`, every type
of `terrain_types.ron` required, checked by `check_dust_terrain`):

| Type | amount | lighten | life s | size m | puff colour (sRGB, unlit) |
|---|---|---|---|---|---|
| ore (loose bare earth) | 1.00 | 0.55 (0.60 until WP11.11j4a, whose ore earth is lighter: at 0.60 a yellow stripe fell under 30 at dusk) | 2.8 | 2.0 | 182, 159, 127 |
| road (packed earth) | 0.70 | 0.85 | 3.6 | 2.2 | 212, 195, 163 |
| grass | 0.35 | 0.55 | 1.6 | 1.4 | 156, 150, 109 |
| water, rock, bridge | 0 | - | - | - | none |

The puff (`dust_trail`): alpha 0.60 at its peak (the range check allows 0.05 to 0.6; it was 0.50 until the look change of WP11.11t round 2, see Pictures), with plateau alpha curve `[(0.0, 0.0), (0.08, 1.0), (0.6, 1.0), (1.0, 0.0)]` (WP11.11q0: mean factor 0.760 vs 0.440 for the old tent; `alpha * alpha_curve.mean()` is bounded at `<= 0.5`, and A gives 0.456), grows 1.3 m/s, does not rise (`rise_mps` 0 since
the fix round: a disc lying on the ground stays on it; it was 0.25); a disc is at most `max_px` (320) pixels across at its middle.

Trail opacity model (WP11.11q0, one source at 5 m/s on centre line, smoothstep disc, no spread/wind/fill budget):

| Ground | Old tent mean / max | Plateau A mean / max |
|---|---|---|
| road (life 3.6 s) | 0.49 / 0.64 | 0.74 / 0.88 |
| ore (life 2.8 s) | 0.56 / 0.72 | 0.80 / 0.92 |
| grass (life 1.6 s) | 0.17 / 0.23 | 0.30 / 0.40 |

The readability test (`every_unit_keeps_the_body_limit_on_ground_under_any_amount_of_its_dust`) checks fixed ground opacities up to 1.0 and does not read the effect's curve, so body dE 12.44 and `DUST_MISSES` are unchanged. The known weak case (yellow stripe on a dusty road at dusk) sits at high opacity more often, as X1 tracks.

## How it is drawn: five rules, one test each

| Rule | Why it holds | Test |
|---|---|---|
| **A disc lies on the ground, whole** | `vs_ground`: the quad in the x/z plane, `position_size.w` the diameter in metres (`emit_ground` turns the size, clamped between `limits.min_px` and `max_px` at its middle, back into metres); every corner projected, so every pixel has its own depth | `gpu::haze_gpu::a_dust_disc_is_whole_and_lies_on_the_ground` (one shipped disc on level ground at zoom 0.12: its top and bottom rows within 2 px of the projected far and near edge, height / width within 10 % of the sine of the pitch; measured 107..=151 against 106.4..149.8, 0.750 against 0.721. On the old draw the same disc had 1268 px above its middle row and 234 below) |
| **A unit is never under the dust** | the discs are drawn before the models | `sf_render gpu::haze_gpu::a_unit_is_never_under_the_dust` (a thick cloud between a unit and the camera: every pixel of the unit is the picture without dust bit for bit) |
| **Dust does not write the haze mask** | the effects pipeline has an empty write mask on the mask target | `gpu::haze_gpu::the_shipped_dust_does_not_write_the_haze_mask` (beside a unit with its island, the dust is hazed in full) |
| **Dust is hazed**, like the ground it lies on (smoke: at its own place) | it is in the scene pass; the composite hazes it | `gpu::haze_gpu::a_cloud_of_the_shipped_dust_is_hazed_like_the_ground_it_lies_on` |
| **Dust never carries blend alpha 0** (the glow class marker) and is not in the bloom | smoke class; a buffer of its own, which the emissive draw does not read | `gpu::bloom_gpu::the_shipped_dust_never_carries_blend_alpha_0_and_writes_nothing_into_the_emissive_target`, `fx::dust_tests::dust_never_carries_blend_alpha_0` |

The GPU tests draw discs made by the game's own pool calls (`spawn_ground`, `emit_ground`) from the shipped file
(`tests/gpu/dust_cloud.rs`); `fx::dust_tests::dust_is_drawn_before_the_models_and_by_no_other_pass` shows the game hands its dust to that
draw and to no other (soft smoke on and off). Inside a unit's clear island the dust is as clear of the haze as the ground there (it obeys
the mask, it does not write it).

**Off is the old picture.** With `--dust off` (or `enabled: false`) no dust particle is made, the pool's generator is not drawn from, the
ground list is empty and the renderer records no draw for it: `dust_switched_off_is_the_frame_without_dust` (through the runner's call,
frame by frame against a player the dust was never called on), `a_disabled_dust_changes_nothing`. With dust **on** the other effects'
random numbers differ (the dust draws from the same generator), and a frame with dust has one more draw call.

## The shared pool: cap and drop order

Dust lives in the one pool of `limits.max_particles` (4096), in a queue of its own that counts in the same budget.

1. Dust is **not made** while the pool holds more than `pool_percent` (40 %, 1638 particles; counted in `dust_refused`). The range check
   refuses a `pool_percent` at or above the smoke's `smoke_refuse_percent` (75 %). So with 41 % of the pool alive in other particles (a
   battle) no dust is made at all.
2. Other smoke is refused while the particles **other than the dust** are more than 75 % of the pool (fix round of 18-12-2026: before,
   the dust counted, so dust at its 40 % left the smoke 35 %). A smoke particle that would take the whole pool past 75 % pushes out the
   oldest dust. Dust therefore never keeps smoke (damage, wreck, exhaust, fires) out.
3. A **full** pool that gets a new particle drops **the oldest dust first**, and only without dust the oldest of the rest.

Also at most `max_sources` (96) vehicles x 2 sources a frame. Pinned by `dust_goes_first_when_the_pool_fills` (39 % makes dust, 41 % none),
`sf_render effects::tests::ground_dust_shares_the_budget_and_is_the_first_to_go` (glow) and
`effects::tests::smoke_keeps_its_room_when_dust_is_in_the_pool` (dust at 40 %, smoke up to 75 % with none refused and the dust dropped
oldest first, the glow's last 25 % untouched; dust 40 % and glow 40 %: smoke is still made).

## Readability

No limit was lowered. The owner's tier for dust is the body limit: body dE 12 for a unit on its island, in its own and its neighbours' dust.

* The unit itself is the picture without dust (rule 1 above), in any dust.
* The ground it is read against becomes `ground * (1 - g) + dust * g` at a dust opacity `g`.
  `terrain_readability::every_unit_keeps_the_body_limit_on_ground_under_any_amount_of_its_dust` holds the body limit for every shipped
  light with its grade, every unit model and level, every dusty ground (plain and photo look), at `g` = 0.1, 0.25, 0.45, 0.7 and **1.0**.
  **The worst case tested is therefore a ground that is all dust (opacity 1)**, more than any column makes. Smallest body dE in
  that test: **12.44** (neutral light, grass, opacity 0.1; limit 12). 12 light-and-ground pairs, 5 opacities each.
* The other two limits (close share 0.5, stripe dE 30) are held by the same test under dust, except for a named list of the measured
  misses (`DUST_MISSES`, 16 cases, each pinned by its value within 0.2 dE; a new miss, a miss gone or a value moved fails; fix round of
  18-12-2026, before they were printed only). The close share is never missed; the stripe limit is missed at dusk only: the yellow stripe
  (240, 228, 66) on the road from opacity 0.1 (29.53; the bare road holds it with 30.85 against 30) down to 23.11 at 0.7, the stripe
  (245, 205, 40) on the road from 0.45 (29.33, 28.89 at 0.7), and (240, 228, 66) on grass at opacity 1 (28.99); plain and photo look
  alike. A unit on its island reads by its body (owner's tier); the team stripe of the yellow player at dusk on a dusty road is the known
  weak case, a row for X1's budget table (`wp/11.11s-readability-sum`). The test runs in the plain light (no occlusion, no haze): the
  sum of the veils is X1's.
* Gap: the model reads one unit against the mean of its ground; a dust trail is not even, and the sun shadow on dust is not modelled.

## Rules and pins

| Rule | Pinned by |
|---|---|
| numbers in RON, ranges both ends, unknown fields, the effect smoke class and alpha at most 0.6, `pool_percent` below the smoke's, every terrain type has an entry, classes are movement classes, the crowd's class | `sf_data::effects::tests::the_shipped_dust_is_these_numbers`, `the_loader_refuses_a_broken_dust_section`, `the_dust_table_covers_the_terrain_types_and_names_movement_classes`, `every_shipped_effect_is_these_numbers` (`dust_trail`) |
| a standing vehicle, and one under 0.8 m/s, makes none | `a_standing_vehicle_makes_no_dust` |
| twice the speed, twice the rate, up to full speed | `dust_grows_with_speed_up_to_the_full_speed` |
| none on water or rock; ore > road > grass; none on a bridge deck; none off the map; the cell under a source | `the_ground_decides_the_amount`, `the_ground_under_a_source_is_the_cell_of_the_maps_layer` |
| the colour is the ground's, paled, lit like the ground | `the_colour_is_the_grounds_paled_and_lit_like_the_ground`, `sf_data` `a_puff_is_the_grounds_colour_paled` |
| `max_sources` holds; the cap keeps the vehicles nearest the middle, the same ones every frame; a vehicle on ground without dust takes no place | `max_sources_holds`, `the_cap_keeps_the_vehicles_nearest_the_middle_and_the_same_ones_every_frame`, `a_vehicle_on_a_bridge_does_not_use_a_source` |
| strategic none, middle half | `the_zoom_bands_scale_the_dust` |
| only units the player sees; none off the screen | `only_vehicles_the_player_sees_throw_dust`, `a_vehicle_off_the_screen_makes_no_dust` |
| pool share and drop order; smoke keeps its room | `dust_goes_first_when_the_pool_fills`, `ground_dust_shares_the_budget_and_is_the_first_to_go`, `smoke_keeps_its_room_when_dust_is_in_the_pool` |
| a disc lies on the ground, whole | `gpu::haze_gpu::a_dust_disc_is_whole_and_lies_on_the_ground` |
| a pivot throws a burst | `a_pivot_turn_throws_dust` |
| class factor; foot, vessel, structure none | `only_vehicles_of_a_dust_class_throw_dust` |
| behind the vehicle, kicked back, drifts with the wind | `the_dust_starts_behind_and_is_kicked_back` |
| the disc: alpha curve, own size cap (in metres since the fix round), light, zoom weight; in no other draw | `sf_render effects::tests::ground_dust_is_emitted_only_by_its_own_draw`, `sf_data effects::tests::the_shipped_dust_curve_is_these_keys`, `sf_render effects::tests::an_alpha_curve_replaces_the_tent`, `sf_game fx::dust_tests::the_games_dust_carries_the_shipped_curve` |
| off = old picture; same input same picture; no effect on the checksum | `dust_switched_off_is_the_frame_without_dust`, `a_disabled_dust_changes_nothing`, `the_dust_is_the_same_every_time`, `the_checksum_of_a_world_is_the_same_with_dust_on_and_off` |
| `--dust`, `--dust-crowd` | `args::tests::the_dust_is_on_unless_switched_off`, `the_crowd_throws_no_dust_unless_asked`; `the_crowd_throws_dust_only_for_the_benchmark` |

`--dust-crowd` is a benchmark switch: the placeholder units of the crowd scene (no stats) throw dust as `dust.bench_crowd` says (tracked,
4.8 m), so `--bench` measures the dust with thousands of moving units. Off by default; nothing else reads it.

## Mutations (each reverted)

Each applied alone, the named tests ran, then `git checkout` (18-12-2026).

| Mutation | Fails |
|---|---|
| the speed gate takes any speed above 0 | `a_standing_vehicle_makes_no_dust` |
| the visibility check removed | `only_vehicles_the_player_sees_throw_dust` |
| `max_sources` not applied | `max_sources_holds` |
| `--dust off` ignored in `dust_of_frame` | `dust_switched_off_is_the_frame_without_dust` |
| the light ignored (1, 1, 1) | `the_colour_is_the_grounds_paled_and_lit_like_the_ground` |
| `terrain_under` reads (z, x) | `the_ground_under_a_source_is_the_cell_of_the_maps_layer` |
| the pool share not applied (limit = capacity) | `dust_goes_first_when_the_pool_fills` |
| the ground's `amount` left out of the rate | `the_ground_decides_the_amount`, `a_pivot_turn_throws_dust`, `dust_goes_first_when_the_pool_fills` |
| a ground of amount 0 gives 0.2 | `the_ground_decides_the_amount`, `the_ground_under_a_source_is_the_cell_of_the_maps_layer` |
| middle zoom at full density | `the_zoom_bands_scale_the_dust` |
| the on-screen check always true | `a_vehicle_off_the_screen_makes_no_dust` |
| the kick turned round | `the_dust_starts_behind_and_is_kicked_back` |
| the crowd throws dust without the switch | `the_crowd_throws_dust_only_for_the_benchmark` |
| the crowd's factor doubled | `the_crowd_throws_dust_only_for_the_benchmark` (crowd 884, tank 429) |
| every class factor 1 | `only_vehicles_of_a_dust_class_throw_dust` |
| a full pool drops the other particles first | `sf_render` `ground_dust_shares_the_budget_and_is_the_first_to_go` |
| `emit_ground` marks its discs glow (blend alpha 0) | `ground_dust_is_emitted_only_by_its_own_draw`; gpu: `the_shipped_dust_never_carries_blend_alpha_0_...`, and the two haze tests |
| the effects pipeline writes 1 into the haze mask | `the_shipped_dust_does_not_write_the_haze_mask` (13.98/255), `a_cloud_of_the_shipped_dust_is_hazed_like_the_ground_it_lies_on` (45.86/255) |
| the ground draw moved to after the models | `a_unit_is_never_under_the_dust` |
| `pool_percent` 41, road amount 0.71 in the RON | `the_shipped_dust_is_these_numbers`, `the_loader_refuses_a_broken_dust_section` |
| a bridge deck with amount 0.15 (as first built) | `every_unit_keeps_the_body_limit_on_ground_under_any_amount_of_its_dust` (overcast, photo deck: 11.66 and 11.63) |

Fix round of 18-12-2026:

| Mutation | Fails |
|---|---|
| the ground dust drawn with `vs_main` (the effects' screen-facing quad) | `a_dust_disc_is_whole_and_lies_on_the_ground` ("the disc is drawn": a quad of a few pixels, the size being metres); the old draw as a whole (pixels and `vs_main`) failed the same test's first version with 1268 px above the middle row and 234 below |
| smoke refused by the whole pool's count again (`self.len()`) | `smoke_keeps_its_room_when_dust_is_in_the_pool` (dust 40 % and glow 40 %: the smoke is refused) |
| a vehicle counted without the ground check | `a_vehicle_on_a_bridge_does_not_use_a_source` |
| the cap keeps the first in entity order (no sort by distance) | `the_cap_keeps_the_vehicles_nearest_the_middle_and_the_same_ones_every_frame` |
| road `lighten` 0.9 | `every_unit_keeps_the_body_limit_on_ground_under_any_amount_of_its_dust` (the road cases of `DUST_MISSES` are gone: the paler dust moves the stripe dE; the test fails on a list that no longer matches) |

WP11.11q0 (`alpha_curve` plateau A):

| Mutation | Fails |
|---|---|
| `life_alpha` ignores the curve | `an_alpha_curve_replaces_the_tent`, `the_games_dust_carries_the_shipped_curve` |
| `None` branch uses `fade_in = 10.0` | `effects_without_curves_keep_the_alpha_and_size_of_before` |
| `From<&EffectDef>` drops shape | `the_games_dust_carries_the_shipped_curve` |
| `eval` returns left key's value | `a_curve_is_linear_between_its_keys` |
| "largest value is 1.0" check removed | `the_loader_refuses_a_broken_effect_curve` |
| plateau key `0.6 -> 0.7` in `effects.ron` | `the_shipped_dust_curve_is_these_keys` |

The haze rule has no mutation of its own that leaves the mask alone: the dust is hazed because it is in the scene pass, and the test
asserts that the haze moves the cloud's pixel by at least 6/255 against a tolerance of 2.

## Cost

`sf_game --crowd --units 5000 --bench --seconds 20 --dust-crowd --dust on|off` (release, GTX 1650, DX12, the benchmark's camera flight,
alternating off/on, four pairs, no other build running on the laptop at the time):

| | frames in 20 s | frame ms p50 | p95 | p99 | cpu p99 | gpu p99 |
|---|---|---|---|---|---|---|
| off | 4049, 3692, 3879, 3939 | 5.32, 5.75, 5.76, 5.67 | 7.33, 7.79, 7.45, 7.33 | 8.04, 8.95, 8.14, 7.98 | 7.80, 8.75, 7.95, 7.77 | 3.91, 3.95, 3.92, 3.94 |
| on | 3668, 3634, 3597, 3711 | 5.60, 5.74, 5.74, 5.73 | 7.30, 7.51, 7.54, 7.32 | 8.00, 8.19, 8.19, 7.89 | 7.82, 8.00, 7.97, 7.67 | 3.91, 3.88, 3.88, 3.92 |

The percentiles do not tell on from off. The frame counts do: a mean frame of 5.14 ms off and 5.48 ms on, 0.3 ms more with dust, with
one off run (3692) inside the on runs' range; so at most about 0.3 ms a frame with 5000 moving units, not shown to be zero. Each on run
made about 3900 puffs and counted about 3.8 million vehicle-frames over `max_sources`: the cap, not the pool share (0 refused), bounds the
work. The flight is mostly at middle and strategic zoom; a close view of 96 sources on loose earth (the pool's 40 % of dust, 1638 discs
in one more draw call) was not benchmarked. These are relative timings on one laptop, not the fps requirement of PLAN section 13.

### The close views against the budget (fix round of 18-12-2026)

The plan's budget (look-v2 section 6) is 0.1 ms typical and 0.5 ms worst. The crowd flight above measures neither, so a measurement of
its own: `sf_render gpu::dust_cost` (ignored, run by hand: `cargo test --release -p sf_render --test gpu -- dust_cost --ignored
--nocapture`). 1920 x 1080, MSAA 4, the game's camera (`camera.ron`), level ground; the dust of a column made by the game's pool calls
with the shipped numbers (two sources a vehicle at full speed, the pool's 40 % kept), drawn and not drawn, six alternating pairs; GPU
frame time = median of 400 frames by the renderer's timestamps. GTX 1650, DX12; no other build ran on the laptop during the runs (no
`rustc` process before or after).

| case | discs alive | without a fill budget: drawn, screens of disc area, GPU on - off | with `max_fill_screens` 1.0 (shipped): drawn, screens, GPU on - off |
|---|---|---|---|
| worst: 40 tracked vehicles on loose earth (`ore`), zoom 0 | 1639 | 852, 18.9, **1.25 ms** | 75, 0.7, **0.049 ms** |
| typical: 20 on the road, zoom 0.12 | 1000 | 669, 8.7, **0.77 ms** | 133, 0.7, **0.086 ms** |
| 20 on the road, zoom 0 | 1000 | 488, 8.2, **0.46 ms** | 87, 0.7, **0.058 ms** |

(Screens of disc area: the ellipses each disc covers, summed, over the screen's area; the budget counts a disc as round, an upper
bound, so 1.0 of budget is about 0.7 of ellipse.) Without a bound the dust was over both budgets: it is a fill cost of about 0.07 to
0.09 ms a screen of discs at this resolution, and a column's discs overlap many deep. So `dust.max_fill_screens` (new, 0.1 to 16,
shipped 1.0): `emit_ground` takes the discs from the newest back and stops when their summed area passes the budget, so the oldest (the
faintest, the largest) go first (`effects::tests::the_ground_dust_keeps_to_its_fill_budget_and_drops_the_oldest`; mutation: the budget
ignored fails it). The price is a shorter visible trail at a close zoom when many vehicles move at once; see the pictures. The wall-clock
times of a frame drawn and read back are printed too, but they vary by more than the dust costs (5.7 to 9.2 ms).

## Pictures

`docs/screenshots/wp11.11p/` (fix round of 18-12-2026; the game itself, release, GTX 1650, 1600 x 900): `sf_game --sandbox
--fight --light day|dusk --dust on|off --shots DIR --shots-zooms 0.25 --shots-tick N --focus X,Z`, each pair on and off **at the same
tick** (the run was repeated until the two ticks matched; the tick is in the file name and the picture). `road_*`: the blue column
crossing the road band (focus 525,520, tick 228 by day, 232 at dusk); `grass_*`: a red tank driving over grass towards the water
(focus 498,506, ticks 161 and 160). Dust on: pale flat patches on the ground behind the moving tanks (by day on the road most
clearly behind the second tank), nothing on the tanks; on grass hardly anything. Read honestly, the dust is faint in this
scene: the tanks of the fight stop to fire and a standing vehicle makes none, and grass gets half the road's amount (owner
decision D6 keeps road 0.7 above grass 0.35). The one look check of this round: the same road shot with the fill budget raised to
16 screens shows the same patches, so the budget (above) is not what makes them faint at this zoom; no look number was changed
(the readability pins of the dust hold for the shipped opacities). The column-on-a-road replay of the first round is not in the
repo, so these pictures replace its sixteen.

### WP11.11t round 2: the road's dust raised (18-12-2026)

Asked: a clear trail behind a column on a road at zoom 0.25, day and dusk, inside every bound. Changed in `effects.ron` only:
`dust_trail` alpha 0.50 to **0.60**, road `lighten` 0.70 to **0.85** (puff colour (207, 187, 151) to (212, 195, 163)), `life_s` 2.6 to
**3.6**, `size_m` 1.8 to **2.2**; the road's `amount` stays 0.70 (it must stay under the ore's, `the_shipped_dust_is_these_numbers`, and
0.9 put the pivot burst over its pinned 140 to 250). Pairs at the same tick, the old numbers (this branch's build before the change) and
the new: `docs/screenshots/wp11.11t/road_day_dust_{before,after}_zoom0.25_tick220.jpg`, `road_dusk_dust_{before,after}_zoom0.25_tick219.jpg`
(`sf_game --sandbox --fight --light day|dusk --dust on --shots DIR --shots-zooms 0.25 --shots-tick 200 --focus 525,520`, release, GTX
1650, 1600 x 900). Read honestly: more pale discs show behind the second tank and the artillery than before, but it is **still not a
clear trail**. What stops it: the loader's range check of the dust effect's alpha, **at most 0.6** (`in_range("dust.effect alpha", ..,
0.05, 0.6)` in `sf_data::effects`, code, not RON), now used to its end; the asked look would need about 0.85 (tried: refused by the
loader). The colour has little room too: the road (180, 146, 92) and `pale` (218, 204, 176, shared by every ground) are close, so at
`lighten` 1.0 the puff would be (218, 204, 176), 6 to 13 levels paler than now. The readability bounds are not what stops it: the body
limit holds with the same margin (smallest 12.44, neutral on grass at opacity 0.1; the road is not the smallest), `max_fill_screens` is
unchanged (1.0), two stripe misses at dusk are gone (opacity 0.7, the orange stripe on the road) and the other twelve moved by at most
0.66 dE (re-pinned, `DUST_MISSES`). The cost bench (`gpu::dust_cost::what_the_ground_dust_costs`, release, same machine) with the new
numbers: worst 75 drawn, 0.7 screens, GPU on - off **0.047 ms** (was 0.049); typical road at zoom 0.12: 1400 discs alive (was 1000, the
longer life), 100 drawn, 0.7 screens, **0.076 ms** (was 0.086); road at zoom 0: 68 drawn, **0.042 ms** (was 0.058). `max_fill_screens`
caps the fill, so the longer, larger puffs cost nothing more; the budget (0.1 typical, 0.5 worst) holds.
See also WP11.11q0: `dust_trail` now carries plateau A `alpha_curve: [(0.0, 0.0), (0.08, 1.0), (0.6, 1.0), (1.0, 0.0)]` (`docs/rules/effects.md`, `docs/screenshots/wp11.11q0/`).

## Gaps

No flipbook of its own (flat soft discs); the dust takes no sun shadow and no ambient occlusion of its own; a disc in front of a unit is
hidden by it even where real dust would hang before its tracks; no dust from infantry or from vessels (a wake is another WP); the sources
are not at a model anchor; wheels are told from tracks only by the class factor; the drift is one constant wind, not the foliage's wind
field; the stripe and close-share limits are not held under dust (see Readability).
