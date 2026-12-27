# Animated effect sprites: the data (WP11.11q1a)

The sprite atlas `assets/fx/fx_atlas.png` (WP11.12s) holds the pictures of fire, smoke, earth, sparks and muzzle
flashes. This package is the **data side** of drawing them: `sf_data::sprites` reads and checks the atlas part
(`sprite_atlas`) of `assets/fx/fx_manifest.ron`, and `sf_data::sprite_table` reads and checks
`assets/config/sprites.ron`, which says what each event shows. Shots, hits and
deaths of a match are drawn from it since q1c ([`effects.md`](effects.md), section 12), by the renderer of q1b
([`sprite_pass.md`](sprite_pass.md)), and standing fires (`flames` with their emitters) since q1c-2. Presentation only: `sf_sim` is untouched, no checksum depends on it. The numbers are
start values, to be tuned with pictures (q1d). A rule for flashing or reduced motion is **not** decided and not in
the file.

## What each event will show

| Event | Shows | Numbers mean |
|---|---|---|
| Shot (`fire`, by damage type, by weapon where it differs) | a muzzle flash along the barrel; cannons add grey wisps and ground dust, rockets a small fireball and a wisp | `size` times the entry's world size in the manifest; `time_ms` how long; `count` pieces that start scattered over `spread_m` metres; `delay_ms` how much later than the event it begins (left out = 0); `motion` below |
| Light of a shot, hit or death | a short flash of light on ground and units | `radius_m`, `colour` (sRGB), `strength`, `time_ms` (nothing is left of it by then) |
| Hit (`impact`, by damage type) | dust and chunks for bullets (sparks added on armour), earth, chunks and a fireball for cannon and rocket, more of it for shell and demolition | as above; `armour` is added when the target is a vehicle or a structure |
| Miss | one ground-tinted dust puff | as above |
| Death (`death`, by class: infantry, small, vehicle, structure) | dust for infantry; a fireball and a later, smaller one beside it (a small vehicle has one), thrown earth, a ring of dust, chunks and embers in arcs and black smoke that stands 2 to 3 s for the others | as above |
| Streak (`streaks`) | a `spark` that flies from the muzzle to the hit, for instant weapons | `one_in`: one shot in so many; `time_ms` how long it flies; `size` times the spark, which says how thick it is; `length_m` how long it is along the line, never longer than it has flown (0 = as long as the spark) |
| Projectile in flight (`projectile`) | a `spark` along the velocity in place of the tracer dots | `size`, `length_m` |
| Burning (`flames`: damaged vehicle, damaged structure, wreck, rubble) | `flames_min` to `flames_max` looping flames, embers and black wisps, a flickering glow | `size` times the flame on a body of `body_m` metres (larger or smaller with the body, 0.6 to 2 times); `height`, `back` (shares of the length) and `spread_m` say where on a model without anchors; `anchor_spread_m` how far from an anchor its second and further flames stand; `per_s` pieces a second, with a `motion`, `grow` times as large at the end; `strength` of the glow; `flicker` the share of its radius |
| Burning down (`life` of wreck and rubble) | the same fire, less and less | at the share `at` of its life `fire` of the flames, embers and light, `smoke` of the smoke, `thick` times as thick |
| Guided rocket (`flames.trail`) | small grey wisps behind it | an emitter as above |

A **book** (fire, smoke, earth) is played whole in the piece's `time_ms`, faster or slower than its own `frame_ms`; the
looping flame keeps its own.

**`motion`** of a piece or an emitter (left out of a piece: it stays where it started):

| Field | Unit | Range | Means |
|---|---|---|---|
| `spread_mps` | m/s | 0 to 30 | level, away from the event: each piece its own direction and a speed from 0 to this |
| `rise_mps` | m/s | 0 to 30 | up, at the start |
| `gravity_mps2` | m/s² | 0 to 30 | what it falls by; 0 = it keeps climbing |
| `drag_per_s` | 1/s | 0 to 20 | the outward speed dies out: `e^(-drag t)` of it is left after `t` seconds; the rise is not slowed |
| `drift` | share | 0 to 1 | how much of the wind it goes along with |

The first values: chunks fly out and are back down when their time is over, dust fans out low and slows, smoke climbs and
drifts, sparks are fast and short, chunks and embers of a death go up in arcs and are back down when their time is over.

**`strength`** of a light: in its middle the scene is multiplied by `1 + L`, where `L` is `colour` in linear light times
`strength` (0.05 to 8). 1.0 with white doubles what is there; a cannon's flash has 2.0, a steady fire 0.8. `L` is what the
renderer's light quad takes.

`tint`: `Plain` as drawn, `Ground` the colour of the ground there, `GreySmoke`, `BlackSmoke` and `WhiteSteam` the three rows of `smoke`:
`colour` (sRGB) multiplied into a lit entry, `opacity` (0.05 to 1) into colour and cover alike. Zoom bands (middle halves
the counts of shots and hits, not of deaths, strategic shows only the death flash) stay those of `effects.ron` (`limits.middle_factor`), and are not
repeated here.

Budget: `fill.max_fill_screens` (2.0; standing fires at most `flames.share`, 0.75, of it, so that shots, hits and deaths always keep the 0.5 they had) is the area of all sprite quads of a frame, in screens. Over it, the entries of
`fill.shrink` are drawn smaller first, each down to its share of its side (wisp 0.5, then dust 0.7, then earth 0.7) and only as
much as is needed; they grow back by `fill.grow_back_per_s` (1.5) of their side a second. Only then do entries go, in the
order of `fill.drop_order` (wisp, earth, dust, chunk, ember, fireball, flame: chunks and embers cost next to nothing), the
oldest of an entry first. The entries of
`fill.never_drop` (the three muzzle flashes, the spark and the dot) are drawn even when they alone are over the budget, so
the budget is a promise about everything else. Every entry is in one of the two lists; a muzzle flash is refused in the
drop order. `entries` gives every entry that is drawn its size on the screen between `min_px` and `max_px`. `lights` caps
the light quads of a frame (64, what the renderer's buffer holds), of them those of steady fires (8), and the area they
cover together (`max_light_screens`, 0.5 screens; standing fires at most `flames.light_share`, 0.4, of it, so that shots, hits
and deaths always keep 0.3): a light costs what it covers. The lamps of working buildings are not part of it: they have
`working.max_lamp_screens` (1.0) of their own, so all light quads together cover at most 1.5 screens.

One event makes at most 24 pieces, those on armour included; one burning object has at most 32 sprites at a time (its
flames, and per emitter `per_s` times `time_ms`).

**Which check runs when.** `SpriteTable::parse` checks ranges, double keys and the limits per event; `check_atlas` the
entries; `embedded` runs both. `check_defs` (damage types and weapons) is run by the tests and when the game
builds its `SpriteBook` at the start.

## Rules

| Rule | Pinned by |
|---|---|
| The atlas part of the manifest is read with the same types the generator writes it with, and refused when a frame leaves the picture, two frames share a cell, a count (columns, frames, cell size, picture size, span, world size) is 0, columns exceed frames, a book or a loop has `frame_ms` 0, a loop has one frame, a pivot is over 100, the gutter is under 4, or a side of the picture is over 8192; a number too big for the sums is refused, not wrapped. The shipped atlas (2048 x 1024, cells of 128, gutter 4) is pinned with all fields of its twelve entries. | `the_shipped_atlas_is_read_and_pinned`, `a_broken_atlas_is_refused`, `numbers_that_would_overflow_are_refused`, `a_loop_needs_two_frames`, `the_kinds_are_pinned` (sf_data) |
| The generator's output is unchanged by the move of the types: its pinned checksum of `fx_manifest.ron` and its `--check` still hold, and its tests read the manifest back with these types. | `the_manifest_says_what_the_atlas_holds`, the pin of `fx_manifest.ron` in `tests/fx.rs` (sf_fx_gen) |
| `sprites.ron` is read and range-checked: counts 1 to 16, sizes 0.05 to 8, times 10 ms to 10 s, `delay_ms` 0 to 2000, spread 0 to 10 m, `length_m` 0 to 8 m, `nearer_m` 0 to 10 m, light radius 0.5 to 30 m and time 10 ms to 2 s, smoke opacity 0.05 to 1, `one_in` 1 to 16, flames 1 to 8, `per_s` 0 to 60, `flicker` 0 to 1, fill and light screens 0.05 to 4, a share of `shrink` 0.25 to 1 and `grow_back_per_s` 0.1 to 20, at most 64 lights, `min_px` 1 to 64 under `max_px` 16 to 1024, a piece list never empty, no name twice in a drop list; an unknown field or a NaN is refused. | `a_broken_table_is_refused` (sf_data) |
| The five numbers of a `motion` are in the ranges of the table above, and all five are written. | `a_motion_out_of_range_is_refused` (sf_data) |
| The strength of every light, flashes and steady fires, is 0.05 to 8. | `a_light_strength_out_of_range_is_refused` (sf_data) |
| A key written twice in a map (a damage type, a weapon, an entry) is refused. | `a_key_written_twice_is_refused` (sf_data) |
| An event of more than 24 pieces, or a fire of more than 32 sprites at a time, is refused. | `an_event_that_asks_for_too_much_is_refused` (sf_data) |
| The shipped numbers are pinned, whole rows: fill, limits, lights, smoke, every shot, hit, miss, death, streak, the projectile and the flames. | `the_shipped_fill_entries_and_lights_are_pinned`, `the_shipped_shots_are_pinned`, `the_shipped_hits_misses_and_deaths_are_pinned`, `the_shipped_streaks_projectile_and_flames_are_pinned` (sf_data) |
| The chunks of every hit are back at the height they started from when their time is over, within a tenth. | `the_shipped_chunks_fly_out_and_fall_back` (sf_data) |
| So are the chunks and the embers of every death. | `the_shipped_chunks_and_embers_of_a_death_fly_in_arcs` (sf_data) |
| The numbers of a fire are in range: `share` and `light_share` 0.05 to 0.9, `anchor_spread_m` 0 to 2 m, `wind_times` 0 to 20, `body_m` 0.5 to 50, `height` 0 to 1, `back` -0.5 to 0.5, `grow` 1 to 8, the rows of `life` 0 to 1 and in order of `at`. | `a_broken_table_is_refused` (sf_data) |
| Every entry the table names is in the atlas; a row of limits is for a real entry; the projectile turns along its velocity; no muzzle flash is in the drop order. | `every_name_must_be_in_the_atlas` (sf_data) |
| Everything that is drawn has a row of limits: pieces, pieces on armour, the projectile, emitters, the spark of the streaks and the flame of the flames. | `everything_that_is_drawn_has_size_limits` (sf_data) |
| Only an entry of the drop order is in `shrink`. | `every_name_must_be_in_the_atlas` (sf_data) |
| Every entry with limits is in the drop order or in `never_drop`, not in both. | `every_entry_is_dropped_in_turn_or_never` (sf_data) |
| The atlas has a looping flame, and while there are streaks a spark that turns `Along`. | `a_mapped_but_empty_flame_atlas_is_refused`, `a_streak_needs_a_spark_that_turns_along_the_line` (sf_data) |
| Every damage type of `unit_classes.ron` has a shot and a hit; every weapon of `weapon_defs.ron` resolves to both; a name that is no damage type or weapon is refused; the death classes are those of `effects.ron` and each has pieces. | `every_damage_type_and_weapon_of_the_shipped_data_is_mapped`, `an_unmapped_damage_type_or_unknown_name_is_refused` (sf_data) |

## Gaps

* No hit by weapon id (only by damage type), no tint on a hit by the target's armour, no damage-type streak for
  `demolition`; the infantry death, the demolition shot and the howitzer's wisp and
  dust are guesses. So are the motions, the strengths of the lights and the two smokes: they start from `effects.ron` and
  have not been seen on a picture.
* **Some fire anchors hang over the model.** The `fx_fire*` nodes of the heavily damaged barracks, power plant, vehicle factory
  and silo lie 0.5 to 1.8 m above the surface under them. A flame stands with its foot on its anchor, so there it burns that much
  above the roof. That is in the model files and is to be put right there.
* Hot reload is not wired (the file is not routed in `look_reload.rs`).
* The cross-check of the death classes against the sizes of the shipped units is not done: the class of a unit is
  worked out in the game (`effects.ron` thresholds), and the table has an entry for each of the four classes.
