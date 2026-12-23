# Build plans WP11.11j4 (ore ground) and WP11.11l2 (small-arms glow)

**Two packages.** They share no files and no tests, and b is a two-hour config fix that should not wait for a.

## a) WP11.11j4 "Ore ground and crystals"

**Goal.** Ore reads as natural ground with blue-grey crystals; a player sees at a glance where ore is and how much is left.

**Facts.**
- The game draws the generated look, not the photo tiles: `ore_0` to `ore_3` only load with the `--terrain-photo` dev switch (`terrain_photo.ron:1-3`).
- The blobs are `Pattern::Flecks` (`terrain_look.rs:540-548`): noise at 24 cells per tile, thresholded over a 0.06 ramp, colour (226,138,66) on (98,59,38) (`terrain_look.ron:90-96`). That gives large, hard, saturated blobs.
- Fill is four levels that lower `flecks_percent` and shift the ground colour (`terrain_look.ron:50-57`).
- The hard edge: ore is outside the splat family (`terrain.wgsl:528,568`), so it meets the detailed splat ground through the plain 2 m type ramp, with no height blend and no shared detail. The cracked-earth band (5 m, `terrain_weights.ron:8`) is on the grass side only.
- Crystal models exist but are unused: `neutral_ore_field_stage_01..04.glb` (`models.ron:65-68`); the `ore_field` entity is unused.
- No haze or glow on ore. The debug overlay colour is (232,184,32) (`cell_overlay.ron:28`).
- Standing decision: crystals blue-grey, re-tint flecks and minimap in the same PR, per-cell hashed crystal instances driven by `OreView` fill, presentation only (`neutral-objects-plan.md:2,12`). It is listed as 6 h, after n4, in `open-items.md:148`.

**Decision.** Cheapest first, as j4a. Models follow as j4b.

**j4a steps (5 h).**
1. Flecks to small blue-grey glints (2 h): noise frequency 24 to about 96, softer ramp, fleck colour about (128,140,152), contrast 0.18 to 0.12.
2. Ground per level becomes a dark earth near `earth_cracked` (1 h). Fill is then read from glint density, not hue.
3. Minimap per level becomes blue-grey, light to dark by fill (1 h).
4. Soften the border (1 h): raise the ore band in `terrain_weights.ron` so earth is full at the border, and bring level 0 within about dE 6 of the earth far mean.

**j4b (6 h, after n4).** Hashed crystal instances per cell from `OreView`, with count and size by fill level.

**Tests (CPU).**
- Update `the_shipped_terrain_colours_are_pinned`, `the_minimap_colours_are_clearly_different` (at least 50 apart), `the_minimap_colour_stays_near_the_look`, `the_minimap_colours_say_what_the_types_are` ("ore warm" must become "ore cool": a rule change, to be listed).
- Update `crates/sf_render/tests/cpu/ore_look.rs`.
- New: `ore_levels_differ_by_fleck_share`, `empty_ore_is_close_to_cracked_earth`, `ore_fleck_blobs_are_small` (largest connected fleck area), and the body dE of every unit on every ore level in `terrain_readability.rs`.

**May move.** `terrain_types_far_320.png`, `terrain_close/far_320.png`, the minimap goldens, the weight-mask FNV and share pins (step 4), tuft counts on `m1`/`m2`, and dust colour on ore (`effects.ron:200` lightens the ground colour).

**Risks.** Blue-grey ore lands near rock (146,142,136) and water (48,92,90) on the minimap, so the 50-apart test decides the exact value. Veyran slate bodies may fall under 12 on the new ground. Colour-only fill may read weaker than today until j4b.

## b) WP11.11l2 "Small-arms glow"

**Goal.** A rifle hit or shot is a brief spark, not a lamp at the feet.

**Facts.**
- It is not dust: a rifle is `bullet`/`Instant` and its damage type gives only `flash_bullet` and `spark_bullet`, both glow.
- `spark_bullet` is 3 additive discs, 0.5 m growing 2 m/s, colour (255,220,150), alpha 1.0 (`effects.ron`, "Hits").
- They spawn at the target's middle, 0.6 m up (`fx.rs`, `FxKind::Impact`, `hit_height_m`), i.e. inside the legs. The quad's depth is its centre's (`effect.wgsl:11-12`), so the body hides the middle and the light shows either side of the feet, exactly as in the pictures.
- Set v3 riflemen have no muzzle node, so `flash_bullet` (0.9 m) spawns by rule at 0.22 times body length (`fx.rs:706-713`), also near the ground.
- Every glow particle goes fully into bloom (`bloom_look.ron` `shares.particles: 1.0`), at gain 2.5 and strength 0.8 by day (`light_look.ron:61`). A noon flash carries as much halo as night would want.
- Reload is 1, so it is near-continuous.

**Decision.** Config only.

**Steps (2 h).**
1. `spark_bullet` and `spark_precision`: count 3 to 2, size 0.5 to 0.25, alpha 1.0 to about 0.5.
2. `flash_bullet`: size 0.9 to 0.5.
3. Day and overcast bloom gain 2.5 to about 1.2; leave dusk.
4. (Done in #295: the wording in `docs/screenshots/wp11.11j1b/README.md`.)

A later option, not in this package: a per-effect bloom share (code, 3 h).

**Tests.** New CPU test `small_arms_glow_stays_small` in the `sf_data` effects tests, bounding size times alpha of the bullet and precision effects. Update the bloom look pins (`bloom/tests.rs`, light look pins). Take one picture pair, day and dusk.

**May move.** Any bloom or effect golden that uses the shipped day gain; the screenshots.

**Risks.** Tank and shell flashes by day also lose halo with step 3. If that is unwanted, do steps 1 and 2 only.

**Not verified.**
- That glow alpha scales colour (inferred from `fx.rs:2139`).
- Which of spark and flash dominates the pictures.
- Whether steps 1 and 2 alone are enough.

**Numbering.** `PLAN.md:619-620` lists 11.11 only by letter, so j4 (terrain family, after j3) and l2 (bloom family) fit. I did not check whether either is already taken in `docs/progress.md`.
