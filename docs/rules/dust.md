# Dust behind moving vehicles (WP11.11p, presentation only)

Two sources of dust behind every moving tracked, wheeled or hover vehicle the local player sees. Nothing here reads or writes
`sf_sim`; no checksum depends on it (`the_checksum_of_a_world_is_the_same_with_dust_on_and_off`). `--dust on|off` (default on) and
`dust.enabled` in `assets/config/effects.ron`. All numbers are in the `dust` block and the `dust_trail` effect of `effects.ron`,
range-checked on load (`sf_data::effects`).

## Where the plan and the code differ (the code wins)

* **Drawn on the ground before the models, not as soft puffs after them.** The plan has "smoke class (lit, soft), today's puffs". Built
  that way first, the dust had to stay nearly invisible: the readability limits leave almost no room for a veil over a unit (the day
  light on grass bore a veil of 0.022 over body and ground before the body limit of dE 12 was missed; measured with the soft puffs), and a
  vehicle in a column drives through its leader's dust. So the dust is drawn as flat discs of the effects pipeline in a draw of its own,
  after the terrain, the decals and the contact shadows and **before every model** (`Renderer::set_ground_effects`): a unit or a structure
  covers the dust where it stands and is never under it, however thick the dust is. It reads as dust lying low on the ground.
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
4. on the screen (`cull_margin`), and fewer than `max_sources` (96) vehicles have made dust this frame (the rest are counted in
   `dust_sources_capped`);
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
| ore (loose bare earth) | 1.00 | 0.60 | 2.8 | 2.0 | 170, 146, 121 |
| road (packed earth) | 0.70 | 0.70 | 2.6 | 1.8 | 207, 187, 151 |
| grass | 0.35 | 0.55 | 1.6 | 1.4 | 156, 150, 109 |
| water, rock, bridge | 0 | - | - | - | none |

The puff (`dust_trail`): alpha 0.50 at its peak (the range check allows 0.05 to 0.6), grows 1.3 m/s, rises 0.25 m/s; a disc is at most
`max_px` (320) pixels across.

## How it is drawn: four rules, one test each

| Rule | Why it holds | Test |
|---|---|---|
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
   refuses a `pool_percent` at or above the smoke's `smoke_refuse_percent` (75 %).
2. Other smoke is refused above 75 %, as before.
3. A **full** pool that gets a new particle drops **the oldest dust first**, and only without dust the oldest of the rest.

Also at most `max_sources` (96) vehicles x 2 sources a frame. Pinned by `dust_goes_first_when_the_pool_fills` (39 % makes dust, 41 % none)
and `sf_render effects::tests::ground_dust_shares_the_budget_and_is_the_first_to_go`.

## Readability

No limit was lowered. The owner's tier for dust is the body limit: body dE 12 for a unit on its island, in its own and its neighbours' dust.

* The unit itself is the picture without dust (rule 1 above), in any dust.
* The ground it is read against becomes `ground * (1 - g) + dust * g` at a dust opacity `g`.
  `terrain_readability::every_unit_keeps_the_body_limit_on_ground_under_any_amount_of_its_dust` holds the body limit for every shipped
  light with its grade, every unit model and level, every dusty ground (plain and photo look), at `g` = 0.1, 0.25, 0.45, 0.7 and **1.0**.
  **The worst case tested is therefore a ground that is all dust (opacity 1)**, more than any column makes. Smallest body dE in
  that test: **12.44** (neutral light, grass, opacity 0.1; limit 12). 12 light-and-ground pairs, 5 opacities each.
* The other two limits (close share 0.5, stripe dE 30) are limits of the bare ground; under dust they are measured and printed by the
  same test, not held. Measured: the close share is never missed;
  the stripe limit is missed at dusk only: the yellow stripe (240, 228, 66) on the road from opacity 0.1 (the bare road holds it with
  30.85 against 30), the stripe (245, 205, 40) on the road from 0.45, and (240, 228, 66) on grass at opacity 1. A unit on its island reads by its body
  (owner's tier); the team stripe of the yellow player at dusk on a dusty road is the known weak case.
* Gap: the model reads one unit against the mean of its ground; a dust trail is not even, and the sun shadow on dust is not modelled.

## Rules and pins

| Rule | Pinned by |
|---|---|
| numbers in RON, ranges both ends, unknown fields, the effect smoke class and alpha at most 0.6, `pool_percent` below the smoke's, every terrain type has an entry, classes are movement classes, the crowd's class | `sf_data::effects::tests::the_shipped_dust_is_these_numbers`, `the_loader_refuses_a_broken_dust_section`, `the_dust_table_covers_the_terrain_types_and_names_movement_classes`, `every_shipped_effect_is_these_numbers` (`dust_trail`) |
| a standing vehicle, and one under 0.8 m/s, makes none | `a_standing_vehicle_makes_no_dust` |
| twice the speed, twice the rate, up to full speed | `dust_grows_with_speed_up_to_the_full_speed` |
| none on water or rock; ore > road > grass; none on a bridge deck; none off the map; the cell under a source | `the_ground_decides_the_amount`, `the_ground_under_a_source_is_the_cell_of_the_maps_layer` |
| the colour is the ground's, paled, lit like the ground | `the_colour_is_the_grounds_paled_and_lit_like_the_ground`, `sf_data` `a_puff_is_the_grounds_colour_paled` |
| `max_sources` holds | `max_sources_holds` |
| strategic none, middle half | `the_zoom_bands_scale_the_dust` |
| only units the player sees; none off the screen | `only_vehicles_the_player_sees_throw_dust`, `a_vehicle_off_the_screen_makes_no_dust` |
| pool share and drop order | `dust_goes_first_when_the_pool_fills`, `ground_dust_shares_the_budget_and_is_the_first_to_go` |
| a pivot throws a burst | `a_pivot_turn_throws_dust` |
| class factor; foot, vessel, structure none | `only_vehicles_of_a_dust_class_throw_dust` |
| behind the vehicle, kicked back, drifts with the wind | `the_dust_starts_behind_and_is_kicked_back` |
| the disc: alpha curve, own size cap, light, zoom weight; in no other draw | `sf_render effects::tests::ground_dust_is_emitted_only_by_its_own_draw` |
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

## Pictures

`docs/screenshots/wp11.11p/` (the game itself, `sf_game --match ... --replay ... --shots`, GTX 1650; the tick is in the file name and
in the picture): a column of six light tanks driving east, on a map with a road band and on a map of grass, in the `day` and the `dusk`
light, `--dust on` and `--dust off`, at zoom 0.22 (close) and 0.4 (middle band, half the dust). `road_*_on_zoom0.22_*`: pale puffs lie
along the track marks behind each tank and round its tail, the tank itself is clean. `grass_*_on_*`: fewer, smaller, greener puffs. At
zoom 0.4 the dust is a faint paler line. The game ran at about 6 frames a second while the pictures were taken (the frame step is capped
at 0.1 s), so the puffs are fewer and more in clumps than in play. The scratch map and replay are not in the repo.

## Gaps

No flipbook of its own (flat soft discs); the dust takes no sun shadow and no ambient occlusion of its own; a disc in front of a unit is
hidden by it even where real dust would hang before its tracks; no dust from infantry or from vessels (a wake is another WP); the sources
are not at a model anchor; wheels are told from tracks only by the class factor; the drift is one constant wind, not the foliage's wind
field; the stripe and close-share limits are not held under dust (see Readability).
