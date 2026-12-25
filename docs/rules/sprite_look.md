# Animated effect sprites: the data (WP11.11q1a)

The sprite atlas `assets/fx/fx_atlas.png` (WP11.12s) holds the pictures of fire, smoke, earth, sparks and muzzle
flashes. This package is the **data side** of drawing them: `sf_data::sprites` reads and checks the atlas part
(`sprite_atlas`) of `assets/fx/fx_manifest.ron`, and `sf_data::sprite_table` reads and checks
`assets/config/sprites.ron`, which says what each event shows. **Nothing reads either in the game yet.** The
renderer (q1b) draws sprites from the atlas; the mapping of game events to them (q1c) reads the table; until then
the game looks as before. Presentation only: `sf_sim` is untouched, no checksum depends on it. The numbers are
start values, to be tuned with pictures (q1d). A rule for flashing or reduced motion is **not** decided and not in
the file.

## What each event will show

| Event | Shows | Numbers mean |
|---|---|---|
| Shot (`fire`, by damage type, by weapon where it differs) | a muzzle flash along the barrel; cannons add grey wisps and ground dust, rockets a small fireball and a wisp | `size` times the entry's world size in the manifest; `time_ms` how long; `count` pieces scattered over `spread_m` metres |
| Light of a shot, hit or death | a short flash of light on ground and units | `radius_m`, `colour` (sRGB), `time_ms` |
| Hit (`impact`, by damage type) | dust and chunks for bullets (sparks added on armour), earth, chunks and a fireball for cannon and rocket, more of it for shell and demolition | as above; `armour` is added when the target is a vehicle or a structure |
| Miss | one ground-tinted dust puff | as above |
| Death (`death`, by class: infantry, small, vehicle, structure) | dust for infantry; a fireball, embers and black wisps for the others | as above |
| Streak (`streaks`) | a `spark` from the muzzle to the hit for instant weapons | `one_in`: one shot in so many; `time_ms`; `size` |
| Projectile in flight (`projectile`) | a `spark` along the velocity in place of the tracer dots | `size` |
| Burning (`flames`: damaged vehicle, damaged structure, wreck) | `flames_min` to `flames_max` looping flames, embers and black wisps, a flickering glow | `size` times the flame; `per_s` pieces a second; `drift` the share of the wind; `flicker` the share of the glow radius |

`tint`: `Plain` as drawn, `Ground` the colour of the ground there, `GreySmoke` and `BlackSmoke` a grey or near-black
multiplied into a lit entry. Zoom bands (middle halves the counts, strategic shows only the death flash) stay those of
`effects.ron` (`limits.middle_factor`), and are not repeated here.

Budget: `fill.max_fill_screens` (0.5) is the area of all quads of a frame, in screens. Over it, entries go in the
order of `fill.drop_order` (wisp, chunk, ember, earth), the oldest of an entry first; a muzzle flash is never dropped
(refused in the drop order). `entries` gives every used entry its size on the screen between `min_px` and `max_px`.
`lights` caps the light quads of a frame (64) and, of them, those of steady fires (8).

## Rules

| Rule | Pinned by |
|---|---|
| The atlas part of the manifest is read with the same types the generator writes it with, and refused when a frame leaves the picture, two frames share a cell, a count (columns, frames, cell size, picture size, span, world size) is 0, columns exceed frames, a book or a loop has `frame_ms` 0, a loop has one frame, a pivot is over 100, or the gutter is under 4. The shipped atlas (2048 x 1024, cells of 128, gutter 4, twelve entries) is pinned entry by entry. | `the_shipped_atlas_is_read_and_pinned`, `a_broken_atlas_is_refused`, `a_loop_needs_two_frames`, `the_kinds_are_pinned` (sf_data) |
| The generator's output is unchanged by the move of the types: its pinned checksum of `fx_manifest.ron` and its `--check` still hold, and its tests read the manifest back with these types. | `the_manifest_says_what_the_atlas_holds`, the pin of `fx_manifest.ron` in `tests/fx.rs` (sf_fx_gen) |
| `sprites.ron` is read and range-checked: counts 1 to 16, sizes 0.05 to 8, times 10 ms to 10 s, spread 0 to 10 m, light radius 0.5 to 30 m and time 10 ms to 2 s, `one_in` 1 to 16, flames 1 to 8, `per_s` 0 to 60, `drift` and `flicker` 0 to 1, fill 0.05 to 4 screens, `min_px` 1 to 64 under `max_px` 16 to 1024, a piece list never empty, a drop order without repeats; an unknown field or a NaN is refused. | `a_broken_table_is_refused` (sf_data) |
| The shipped numbers are pinned: fill, limits, lights, every shot, hit, miss, death, streak, the projectile and the flames. | `the_shipped_fill_entries_and_lights_are_pinned`, `the_shipped_shots_are_pinned`, `the_shipped_hits_misses_and_deaths_are_pinned`, `the_shipped_streaks_projectile_and_flames_are_pinned` (sf_data) |
| Every entry the table names is in the atlas and has a row of limits; a row is for a real entry; the projectile turns along its velocity; the atlas has a looping flame and an `Along` spark; no muzzle flash is in the drop order. | `every_name_must_be_in_the_atlas`, `a_mapped_but_empty_flame_atlas_is_refused` (sf_data) |
| Every damage type of `unit_classes.ron` has a shot and a hit; every weapon of `weapon_defs.ron` resolves to both; a name that is no damage type or weapon is refused; the death classes are those of `effects.ron` and each has pieces. | `every_damage_type_and_weapon_of_the_shipped_data_is_mapped`, `an_unmapped_damage_type_or_unknown_name_is_refused` (sf_data) |

## Gaps

* No hit by weapon id (only by damage type), no tint on a hit by the target's armour, no damage-type streak for
  `demolition`; the infantry death, the demolition shot and the wreck flame numbers are not in the plan's table and
  are guesses.
* Hot reload is not wired (the file is not routed in `look_reload.rs`), because nothing reads it.
* The cross-check of the death classes against the sizes of the shipped units is not done: the class of a unit is
  worked out in the game (`effects.ron` thresholds), and the table has an entry for each of the four classes.
