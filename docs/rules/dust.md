# Dust behind moving vehicles (WP11.11p, presentation only)

Two sources of soft dust behind every moving tracked, wheeled or hover vehicle the local player sees. Nothing here reads or writes
`sf_sim`; no checksum depends on it (`the_checksum_of_a_world_is_the_same_with_dust_on_and_off`). `--dust on|off` (default on) and
`dust.enabled` in `assets/config/effects.ron`; off never calls `FxPlayer::dust_trails`, so the particle pool's generator is not touched and
the picture is the one without dust bit for bit (`a_disabled_dust_changes_nothing`; the switch itself is `args::tests::the_dust_is_on_unless_switched_off`).
All numbers are in the `dust` block and the `dust_trail` effect of `effects.ron`, range-checked on load (`sf_data::effects`).

Where the plan and the code differ (the code wins): the plan names "dry earth, sand, grass, road, mud and water" and anchors
`fx_dust_l`/`fx_dust_r`. The shipped terrain types are `grass`, `road`, `water`, `rock`, `ore`, `bridge`, and `road` *is* the packed dry earth
of the terrain look, so it is the dirt and gives the most; there is no separate "road less than dirt". No shipped model has a dust anchor
(set v5 has none either), so the sources come from the role's size (`rear_share`, `gauge_share` of its length) and its facing.

## What it does

Each frame, before `FxPlayer::frame_with` (the runner calls `dust_trails` like `prop_effects`), for every view of the snapshot:

1. a role with a movement class in `dust.classes` (tracked 1, wheeled 0.9, hover 0.4; foot and water are not listed; structures never move);
2. it covered at least `min_speed_mps` (0.8 m/s) in the last tick, or turned at least `turn_burst.min_steps_per_tick` (3 of 256) facing
   steps (a pivot, which has no speed) - the cheapest test first, most units fail it;
3. `snapshot.view_shown`: a unit in the fog or the shroud makes none (the same gate as the exhaust);
4. on the screen (`cull_margin`), and fewer than `max_sources` (96) vehicles have made dust this frame (the rest are counted in
   `dust_sources_capped`);
5. two sources, `rear_share` (0.8) of the model's length behind the middle and `gauge_share` (0.3) of it to each side; the terrain type under
   *each source* (`Map::terrain()`, the runner's lookup; outside the map none) picks the amount and the puff;
6. puffs per second and source = `per_second_at_full` (7) x `min(speed / full_speed_mps, 1)` (full at 8 m/s) x the ground's `amount` x the
   class factor; a pivot uses `turn_burst.per_second` (14) instead of the speed term. None at strategic zoom, `limits.middle_factor` (half) at
   middle zoom, none while the paused snapshot has stood on one tick longer than `still_after_s`;
7. each puff is kicked `kick_mps` (0.7) against the motion (out from the middle for a pivot) and drifts with `wind_mps`
   (`ParticlePool::nudge_newest`).

The colour of a puff is the ground's colour in `terrain_look.ron` taken `lighten` of the way to `pale` (`Dust::puff_colour`, one function,
read by the game's tables and by the readability test), so dust on grass is olive-brown and on the road tan. Table (`by_terrain`, every type of
`terrain_types.ron` required, checked by `check_dust_terrain`):

| Type | amount | lighten | life s | size m | puff colour (sRGB) |
|---|---|---|---|---|---|
| road (dirt) | 1.00 | 0.35 | 1.6 | 0.65 | 193, 166, 121 |
| ore | 0.70 | 0.30 | 1.4 | 0.6 | from the ore ground |
| rock | 0.50 | 0.25 | 1.2 | 0.55 | from the rock |
| grass | 0.35 | 0.40 | 1.0 | 0.5 | 136, 132, 87 |
| bridge | 0.25 | 0.40 | 0.9 | 0.45 | from the deck |
| water | 0.00 | - | - | - | none |

The puff is smoke class (`glow: false`, alpha 0.14, drawn at most 0.14 x 0.875 x `density_gain` 1.5 = 0.18, the range check allows at most
0.25). So it is **hazed like smoke** (`smoke.wgsl` hazes each puff at its own distance), **does not write the haze mask** (effects have an
empty write mask and no shader output) and **does not enter the bloom emissive target** (`vs_emissive` drops every instance with alpha above 0;
`bloom_look.md`).

## The shared pool: cap and what goes first

Dust uses the one ring of `limits.max_particles` (4096). Its own limits: at most `max_sources` 96 vehicles x 2 sources a frame; and **dust is not
made while the pool holds more than `pool_percent` (40 %, 1638 particles)**, which is below the smoke's `smoke_refuse_percent` (75 %): under load
the dust goes first (counted in `dust_refused`), then other smoke is refused at 75 %, and only a pool that is full pushes the oldest particle
out. The range check refuses a `pool_percent` at or above the smoke's. Pinned by `dust_goes_first_when_the_pool_fills` (39 % makes dust, 41 %
makes none and adds nothing).

## Readability

No limit was lowered. Dust is drawn over units and ground alike, so it is a veil, and the three limits of `terrain_readability.rs` have
little room. Two numbers, one budget:

* **`dust.body_veil_max` (0.02), the budget.** `fx::dust_tests::a_vehicle_in_its_own_and_its_neighbours_dust_keeps_the_body_veil_budget` runs
  the worst case it can build: nine light tanks in a block, three abreast and three deep, **one collision body (2.2 cells, 8.8 m) apart**, all
  at full speed (8 m/s) on the road (the dustiest ground), seen from 45, 60 and 80 degrees, and reads the dust opacity over a disc of a third of
  the model's length round each of the nine (three heights, 0.3 to 1.5 m) in every frame of the last 2 s of a 6 s run, so the units behind
  drive through the dust of the units ahead. The opacity uses the shader's own fade (`smoke_look.ron` `soft`: a puff fades over `fade_m` in
  front of the surface behind it) and an upper bound for the soft edge. Measured: **mean 0.0149, peak 0.216** (budget 0.02).
* **What the limits bear.** `terrain_readability.rs::every_shipped_light_keeps_the_three_limits_under_the_dust_veil_budget` lays that veil
  (the budget, on unit and ground alike, in the dust colour of each ground, lit like a top face) over every shipped light with its grade, every
  unit model and level, and requires no case under body dE 12, close share 0.5 or stripe dE 30 on that ground. The probe
  `the_dust_veil_the_limits_bear_report` (bisection, `--ignored`) printed the most each light bears: the smallest is **0.022** (day, on grass);
  neutral 0.091 (grass), overcast 0.069 (road), dusk 0.088 (grass); day on the road 0.050. At a veil of 0.03 the day light on grass misses the
  body limit (measured while setting the budget): the budget is 0.02, under it. Grass dust is thinner still (amount 0.35).
* **Not measured, a gap.** The test is a model of the picture (the shader's depth fade, an upper bound for the edge), not a GPU render of the
  puffs over a unit; the real picture has the flipbook's shape and the sun shadow. The screenshots in `docs/screenshots/wp11.11p/` are the check
  by eye.

## Rules and pins

| Rule | Pinned by |
|---|---|
| numbers in RON, ranges both ends, unknown fields, the effect smoke class and alpha at most 0.25, `pool_percent` below the smoke's, every terrain type has an entry, classes are movement classes | `sf_data::effects::tests::the_shipped_dust_is_these_numbers`, `the_loader_refuses_a_broken_dust_section`, `the_dust_table_covers_the_terrain_types_and_names_movement_classes`, `every_shipped_effect_is_these_numbers` (`dust_trail`) |
| a standing vehicle, and one under 0.8 m/s, makes none | `a_standing_vehicle_makes_no_dust` |
| twice the speed, twice the rate, up to full speed | `dust_grows_with_speed_up_to_the_full_speed` |
| none on water; amount by ground; none off the map | `the_ground_decides_the_amount` |
| the colour is the ground's, paled; the puff the pass gets | `the_colour_is_the_grounds_paled`, `a_puff_is_the_grounds_colour_paled` |
| `max_sources` holds | `max_sources_holds` |
| strategic none, middle half | `the_zoom_bands_scale_the_dust` |
| only units the player sees; none off the screen | `only_vehicles_the_player_sees_throw_dust`, `a_vehicle_off_the_screen_makes_no_dust` |
| dust goes first when the pool fills | `dust_goes_first_when_the_pool_fills` |
| a pivot throws a burst | `a_pivot_turn_throws_dust` |
| class factor; foot, vessel, structure none | `only_vehicles_of_a_dust_class_throw_dust` |
| behind the vehicle, kicked back, drifts with the wind | `the_dust_starts_behind_and_is_kicked_back` |
| off = old picture; same input same picture; no effect on the checksum | `a_disabled_dust_changes_nothing`, `the_dust_is_the_same_every_time`, `the_checksum_of_a_world_is_the_same_with_dust_on_and_off` |
| the veil over a body stays within the budget, and the budget within the limits | `a_vehicle_in_its_own_and_its_neighbours_dust_keeps_the_body_veil_budget`, `terrain_readability::every_shipped_light_keeps_the_three_limits_under_the_dust_veil_budget` |
| `--dust`, `--dust-crowd` | `args::tests::the_dust_is_on_unless_switched_off`, `the_crowd_throws_no_dust_unless_asked`; `the_crowd_throws_dust_only_for_the_benchmark` |

`--dust-crowd` is a benchmark switch: the placeholder units of the crowd scene (no stats) throw dust as tracked vehicles of a light tank's length,
so `--bench` measures the dust with thousands of moving units. Off by default; nothing else reads it.

## Cost and gaps

See the PR body for the frame-cost measurement. Gaps: no flipbook of its own (today's smoke puffs); no dust from infantry or from vessels
(a wake is another WP); the sources are not at a model anchor; wheels are not told apart from tracks beyond the class factor; the drift is one
constant wind, not the foliage's wind field.
